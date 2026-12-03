{-# LANGUAGE GADTs #-}
{-# LANGUAGE TypeFamilies #-}

-- | Check the two-equation retained proof accepted by the standalone producer.
module GHC.Driver.NativeNatTransport.Proof
  ( InductionShape(..), inductionShape, checkRetainedProof, checkReflectedProof
  , boxedTheorem, splitLogicalIndices, explicitBinderNames, proofApplication
  ) where

import GHC.Prelude

import Control.Monad (unless)
import Data.List (unsnoc)
import qualified Data.List.NonEmpty as NE
import GHC.Builtin.Modules (gHC_INTERNAL_DATA_TYPE_EQUALITY)
import GHC.Builtin.WiredIn.Types (nilDataCon, unmatchableDataConTy)
import GHC.Core.DataCon (DataCon, dataConFullSig, dataConInstOrigArgTys, dataConName,
                         dataConRepArgBinders, promoteDataCon)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (Type (..), scaledThing)
import GHC.Core.TyCo.Subst (substTyWith)
import GHC.Core.TyCon (tyConArity, tyConDataCons, tyConName)
import GHC.Core.Type (coreFullView, isNativeClosedIndexType, splitFunTy_maybe)
import GHC.Hs
import GHC.Tc.Types (TcGblEnv(tcg_mod, tcg_rn_decls, tcg_type_env))
import GHC.Types.Id (Id, idType)
import GHC.Types.Name (Name, getOccString, nameModule_maybe, nameOccName)
import GHC.Types.Name.Occurrence (mkTcOcc)
import GHC.Types.Name.Reader (WithUserRdr (..))
import GHC.Types.SrcLoc (GenLocated (..), unLoc)
import GHC.Types.TyThing (TyThing(AnId))
import GHC.Types.TypeEnv (lookupTypeEnv)
import GHC.Types.Var (DepFunTyFlag (..), TyVar, TerminationMode (..), VarBndr (..),
                      ForAllTyFlag(..), Specificity(..), cmpForAllTyFlagExactly,
                      isTyVar, varTermMode, varType)

-- | Constructor parameters, nullary base, step, and the fields before its tail.
data InductionShape = InductionShape [Type] DataCon DataCon [Type]

-- | Decode a closed two-constructor index. The step ends in one recursive field.
inductionShape :: Type -> Maybe InductionShape
inductionShape domain
  | TyConApp parent args <- coreFullView domain
  , isNativeClosedIndexType domain
  , [first, second] <- tyConDataCons parent
  , Just constructors <- traverse (fields args) [first, second]
  , [(base, [])] <- filter (null . snd) constructors
  , [(step, Just (prefix, tail_ty))] <- [(con, unsnoc fs) | (con, fs) <- constructors, con /= base]
  , tail_ty `eqType` domain
  , all (not . (`eqType` domain)) prefix
  , null args || not (null prefix)
  = Just (InductionShape args base step prefix)
  | otherwise = Nothing
  where
    fields args con
      | (univs, [], [], [], _, result) <- dataConFullSig con
      , length univs == length args
      , substTyWith univs args result `eqType` domain
      , null (dataConRepArgBinders con)
      , let fs = map scaledThing (dataConInstOrigArgTys con args)
      , tyConArity (promoteDataCon con) == length args + length fs
      = Just (con, fs)
      | otherwise = Nothing

-- | Compare the actual scope and ordered endpoints before examining the body.
checkRetainedProof :: Id -> String -> TcGblEnv -> Either String ()
checkRetainedProof transport requested tc =
    () <$ checkProofUse False transport ((== requested) . getOccString) Nothing tc

-- | Check the exact resolved proof introduced by a source reflection.
-- Nominal equality can convert the same payload in either direction.
-- A boxed result must name the actual reflexivity constructor.
checkReflectedProof :: Id -> Name -> Maybe Name -> TcGblEnv -> Either String (Maybe DataCon)
checkReflectedProof transport requested = checkProofUse True transport (== requested)

checkProofUse :: Bool -> Id -> (Name -> Bool) -> Maybe Name -> TcGblEnv
              -> Either String (Maybe DataCon)
checkProofUse bidirectional transport selects boxed tc = do
    group <- maybe (Left "expected the renamed proof equations") Right (tcg_rn_decls tc)
    let (top, signatures) = case hs_valds group of
            XValBindsLR (HsVBG groups sigs) -> (concatMap snd groups, sigs)
            _ -> ([], [])
    (owner, matches) <- case [(n, body) | L _ FunBind{fun_id = L _ n, fun_matches = body} <- top,
                                       selects n] of
        [(n, body)] | nameModule_maybe n == Just (tcg_mod tc) -> Right (n, body)
        _ -> Left "expected one local proof definition with that name"
    proof <- case lookupTypeEnv (tcg_type_env tc) owner of
        Just (AnId i) -> Right i
        _ -> Left "expected the checked Id of the proof definition"
    (index, params, left, right, boxed_con) <- case boxed of
        Nothing -> do
            (n, ps, l, r) <- transportIndices (idType transport)
            pure (n, ps, l, r, Nothing)
        Just actual -> do
            (n, con, l, r, _) <- boxedTheorem (idType transport)
            require "boxed reflection must return the resolved Refl constructor"
                (actual == dataConName con)
            pure (n, [], l, r, Just con)
    (proof_params, proof_body) <- splitProofParams params (idType proof)
    written_params <- case params of
        [] -> pure []
        _ -> case [names | L _ (TypeSig _ [] [L _ name] (HsWC _ sig)) <- signatures
                         , name == owner, Just names <- [explicitBinderNames sig]
                         , length names == length params] of
            [names] -> pure names
            _ -> Left "proof must name the logical parameters in its explicit signature"
    (retained, result) <- case coreFullView proof_body of
        DepFunTy (VisibleDepFun LogicalMode) n ty
            | varTermMode n == LogicalMode, varType n `eqType` varType index -> Right (n, ty)
        _ -> Left "proof must bind a retained logical variable of the declared Nat kind"
    (refl, lhs, rhs) <- maybe (Left "proof must return Data.Type.Equality.:~: at the declared Nat kind")
        Right (equalityIndices (varType index) result)
    let retain = substTyWith (index : params) (TermVarTy retained : map TyVarTy proof_params)
        endpoints l r = lhs `eqType` retain l && rhs `eqType` retain r
    require "proof equality must match the transport's ordered indices"
        (endpoints left right || (bidirectional && endpoints right left))
    shape <- maybe (Left "expected a closed Nat or list spine kind") Right (inductionShape (varType index))
    checkEquations shape refl owner written_params matches
    pure boxed_con

-- | Decode one erased logical index and a genuine homogeneous boxed equality.
boxedTheorem :: Type -> Either String (TyVar, DataCon, Type, Type, Type)
boxedTheorem ty = case coreFullView ty of
    ForAllTy match (Bndr n flag) result
      | match `eqType` unmatchableDataConTy
      , isTyVar n, varTermMode n == LogicalMode
      , cmpForAllTyFlagExactly flag (InvisibleForAll LogicalMode SpecifiedSpec) == EQ
      , Just (con, l, r) <- equalityIndices (varType n) result -> Right (n, con, l, r, result)
    _ -> Left "expected a boxed equality with one specified logical index binder"

equalityIndices :: Type -> Type -> Maybe (DataCon, Type, Type)
equalityIndices domain result
    | TyConApp eqTC [kind, l, r] <- coreFullView result
    , kind `eqType` domain
    , nameModule_maybe (tyConName eqTC) == Just gHC_INTERNAL_DATA_TYPE_EQUALITY
    , nameOccName (tyConName eqTC) == mkTcOcc ":~:"
    , [con] <- tyConDataCons eqTC = Just (con, l, r)
    | otherwise = Nothing

-- | Separate the induction index and optional explicit logical parameters.
splitLogicalIndices :: Type -> Maybe (TyVar, [TyVar], Type)
splitLogicalIndices ty = do
    (n, rest) <- splitLogical ty
    case splitLogical rest of
        Nothing -> pure (n, [], rest)
        Just (m, body) -> do
            (k, result) <- splitLogical body
            let kind v = varType v `eqType` varType n
            if n /= m && n /= k && m /= k && kind m && kind k
                then pure (n, [m, k], result)
                else Nothing

splitLogical :: Type -> Maybe (TyVar, Type)
splitLogical (ForAllTy match (Bndr v flag) body)
    | match `eqType` unmatchableDataConTy
    , isTyVar v, varTermMode v == LogicalMode
    , cmpForAllTyFlagExactly flag (InvisibleForAll LogicalMode SpecifiedSpec) == EQ =
        Just (v, body)
splitLogical _ = Nothing

splitProofParams :: [TyVar] -> Type -> Either String ([TyVar], Type)
splitProofParams [] body = Right ([], body)
splitProofParams (parameter : rest) ty
    | Just (v, body) <- splitLogical ty
    , varType v `eqType` varType parameter = do
        (vs, result) <- splitProofParams rest body
        pure (v : vs, result)
splitProofParams _ _ = Left "proof must bind the same logical parameters before its retained index"

-- The native checker validates the actual fiber and roles independently.
-- Find the differing index position so either supported argument order works.
transportIndices :: Type -> Either String (TyVar, [TyVar], Type, Type)
transportIndices ty = case splitLogicalIndices ty of
    Just (n, params, ForAllTy _ (Bndr p _) arrow)
        | Just (_, _, _, source, result) <- splitFunTy_maybe arrow ->
            case (coreFullView source, coreFullView result) of
                (AppTy (TyVarTy f) l, AppTy (TyVarTy g) r)
                    | f == p, g == p -> Right (n, params, l, r)
                (TyConApp f xs, TyConApp g ys)
                    | f == g, length xs == length ys
                    , [(l, r)] <- filter (not . uncurry eqType) (zip xs ys) -> Right (n, params, l, r)
                _ -> bad
    _ -> bad
  where
    bad = Left "expected one distinct erased logical index in the declared transport"

checkEquations :: InductionShape -> DataCon -> Name -> [Name]
               -> MatchGroup GhcRn (LHsExpr GhcRn) -> Either String ()
checkEquations (InductionShape _ zero succCon prefix) refl owner params (MG{mg_alts = L _ alternatives}) = do
    clauses <- traverse simpleClause alternatives
    (base, predecessor, step) <- case clauses of
        [([z], base), ([s], step)]
            | Just (zName, []) <- conPattern z
            , zName == dataConName zero
            , Just (sName, fields) <- conPattern s
            , sName == dataConName succCon
            , Just (heads, L _ (VarPat _ (L _ predecessor))) <- unsnoc fields
            , length heads == length prefix, all fieldPattern heads ->
                Right (base, predecessor, step)
        _ | null prefix -> Left "expected exhaustive Zero and Succ predecessor alternatives"
          | otherwise -> Left "expected a base pattern and a constructor with plain fields and a named recursive tail"
    require "base must return Refl" (varExpr base == Just (dataConName refl))
    case unLoc (stripParensLHsExpr step) of
        HsCase _ scrutinee (MG{mg_alts = L _ [alt]}) -> do
            (fun, actualParams, operand) <- maybe (Left "expected the recursive proof call") Right
                (proofApplication scrutinee)
            require "recursive call does not name this declaration" (fun == owner)
            require "recursive proof must forward the lexical logical parameters in order" (actualParams == params)
            require "recursive argument is not the lexical predecessor" (varExpr operand == Just predecessor)
            (pats, rhs) <- simpleClause alt
            case pats of
                [pat]
                    | conPatternName pat == Just (dataConName refl) ->
                        require "step must return Refl" (varExpr rhs == Just (dataConName refl))
                _ -> Left "expected the exact Refl alternative"
        _ -> Left "step must inspect the recursive equality"
  where
    conPatternName pat = case conPattern pat of
        Just (name, []) -> Just name
        _ -> Nothing

    -- Only the recursive tail must be named by the source proof.
    -- The family equations still have to preserve every data field.
    fieldPattern (L _ VarPat{}) = True
    fieldPattern (L _ WildPat{}) = True
    fieldPattern _ = False

simpleClause :: LMatch GhcRn (LHsExpr GhcRn) -> Either String ([LPat GhcRn], LHsExpr GhcRn)
simpleClause (L _ Match{m_pats = L _ pats, m_grhss = GRHSs _ grhss (L _ EmptyLocalBinds{})}) =
    case grhss of
        L _ (GRHS _ [] rhs) NE.:| [] -> Right (pats, rhs)
        _ -> Left "guards or multiple results"
simpleClause _ = Left "local bindings are outside the fragment"

conPattern :: LPat GhcRn -> Maybe (Name, [LPat GhcRn])
conPattern (L _ (ParPat _ pat)) = conPattern pat
conPattern (L _ ConPat{pat_con = L _ (WithUserRdr _ con), pat_args = PrefixCon _ fields}) = Just (con, fields)
conPattern (L _ ConPat{pat_con = L _ (WithUserRdr _ con), pat_args = InfixCon _ l r}) = Just (con, [l, r])
conPattern (L _ (ListPat _ [])) = Just (dataConName nilDataCon, [])
conPattern _ = Nothing

-- | The resolved names of the written outer binders, in source order.
explicitBinderNames :: LHsSigType GhcRn -> Maybe [Name]
explicitBinderNames (L _ (HsSig _ HsOuterExplicit{hso_bndrs = binders} _)) =
    traverse written binders
  where
    written (L _ HsTvb{tvb_var = HsBndrVar _ (L _ n)}) = Just n
    written _ = Nothing
explicitBinderNames _ = Nothing

-- | A named proof, optional explicit lexical type arguments, and one operand.
proofApplication :: LHsExpr GhcRn -> Maybe (Name, [Name], LHsExpr GhcRn)
proofApplication expression = do
    HsApp _ fun operand <- pure (unLoc (stripParensLHsExpr expression))
    (name, args) <- go [] fun
    pure (name, args, operand)
  where
    go args e = case unLoc (stripParensLHsExpr e) of
        HsAppType _ f (HsWC [] (L _ (HsTyVar _ NotPromoted (L _ (WithUserRdr _ n))))) ->
            go (n : args) f
        _ -> (, args) <$> varExpr e

varExpr :: LHsExpr GhcRn -> Maybe Name
varExpr e = case unLoc (stripParensLHsExpr e) of
    HsVar _ (L _ (WithUserRdr _ name)) -> Just name
    _ -> Nothing

require :: String -> Bool -> Either String ()
require message condition = unless condition (Left message)
