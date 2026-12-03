{-# LANGUAGE GADTs #-}
{-# LANGUAGE TypeFamilies #-}

-- | Check the two-equation retained proof accepted by the standalone producer.
module NatTransportProof (checkRetainedProof, checkReflectedProof) where

import Control.Monad (unless)
import qualified Data.List.NonEmpty as NE
import qualified GHC
import GHC.Builtin.Modules (gHC_INTERNAL_DATA_TYPE_EQUALITY)
import GHC.Core.DataCon (DataCon, dataConName, dataConOrigArgTys)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (Type (..))
import GHC.Core.TyCo.Subst (substTyWith)
import GHC.Core.TyCon (isAlgTyCon, tyConDataCons, tyConName)
import GHC.Core.Type (coreFullView, splitFunTy_maybe)
import GHC.Hs
import GHC.Tc.Types (tcg_mod, tcg_type_env)
import GHC.Types.Id (idType)
import GHC.Types.Name (Name, getOccString, nameModule_maybe, nameOccName)
import GHC.Types.Name.Occurrence (mkTcOcc)
import GHC.Types.Name.Reader (WithUserRdr (..))
import GHC.Types.SrcLoc (GenLocated (..), unLoc)
import GHC.Types.TypeEnv (lookupTypeEnv)
import GHC.Types.Var (DepFunTyFlag (..), TyVar, TerminationMode (..), VarBndr (..),
                      isTyVar, varTermMode, varType)

-- | Compare the actual scope and ordered endpoints before examining the body.
checkRetainedProof :: GHC.Id -> String -> GHC.TypecheckedModule -> Either String ()
checkRetainedProof transport requested = checkProofUse False transport ((== requested) . getOccString)

-- | Check the exact resolved proof introduced by a source reflection.
-- Nominal equality can convert the same payload in either direction.
checkReflectedProof :: GHC.Id -> Name -> GHC.TypecheckedModule -> Either String ()
checkReflectedProof transport requested = checkProofUse True transport (== requested)

checkProofUse :: Bool -> GHC.Id -> (Name -> Bool) -> GHC.TypecheckedModule -> Either String ()
checkProofUse bidirectional transport selects checked = do
    (group, _, _, _, _) <- maybe (Left "expected the renamed proof equations") Right
        (GHC.tm_renamed_source checked)
    let (tc, _) = GHC.tm_internals_ checked
        top = case hs_valds group of
            XValBindsLR (HsVBG groups _) -> concatMap snd groups
            _ -> []
    (owner, matches) <- case [(n, body) | L _ FunBind{fun_id = L _ n, fun_matches = body} <- top,
                                       selects n] of
        [(n, body)] | nameModule_maybe n == Just (tcg_mod tc) -> Right (n, body)
        _ -> Left "expected one local proof definition with that name"
    proof <- case lookupTypeEnv (tcg_type_env tc) owner of
        Just (GHC.AnId i) -> Right i
        _ -> Left "expected the checked Id of the proof definition"
    (index, left, right) <- transportIndices (idType transport)
    (retained, result) <- case coreFullView (idType proof) of
        DepFunTy (VisibleDepFun LogicalMode) n ty
            | varTermMode n == LogicalMode, varType n `eqType` varType index -> Right (n, ty)
        _ -> Left "proof must bind a retained logical variable of the declared Nat kind"
    (refl, lhs, rhs) <- case coreFullView result of
        TyConApp eqTC [kind, l, r]
            | kind `eqType` varType index
            , nameModule_maybe (tyConName eqTC) == Just gHC_INTERNAL_DATA_TYPE_EQUALITY
            , nameOccName (tyConName eqTC) == mkTcOcc ":~:"
            , [con] <- tyConDataCons eqTC -> Right (con, l, r)
        _ -> Left "proof must return Data.Type.Equality.:~: at the declared Nat kind"
    let retain = substTyWith [index] [TermVarTy retained]
        endpoints l r = lhs `eqType` retain l && rhs `eqType` retain r
    require "proof equality must match the transport's ordered indices"
        (endpoints left right || (bidirectional && endpoints right left))
    (zero, successor) <- case coreFullView (varType index) of
        TyConApp nat [] | isAlgTyCon nat -> case tyConDataCons nat of
            cs@[_, _]
                | [z] <- filter (null . dataConOrigArgTys) cs
                , [s] <- filter ((== 1) . length . dataConOrigArgTys) cs -> Right (z, s)
            _ -> Left "expected the declared unary Nat constructors"
        _ -> Left "expected a closed unary Nat kind"
    checkEquations zero successor refl owner matches

-- The native checker validates the actual fiber and roles independently.
-- Find the differing index position so either supported argument order works.
transportIndices :: Type -> Either String (TyVar, Type, Type)
transportIndices ty = case coreFullView ty of
    ForAllTy _ (Bndr n _) (ForAllTy _ (Bndr p _) arrow)
        | isTyVar n, varTermMode n == LogicalMode
        , Just (_, _, _, source, result) <- splitFunTy_maybe arrow ->
            case (coreFullView source, coreFullView result) of
                (AppTy (TyVarTy f) l, AppTy (TyVarTy g) r)
                    | f == p, g == p -> Right (n, l, r)
                (TyConApp f xs, TyConApp g ys)
                    | f == g, length xs == length ys
                    , [(l, r)] <- filter (not . uncurry eqType) (zip xs ys) -> Right (n, l, r)
                _ -> bad
    _ -> bad
  where
    bad = Left "expected one distinct erased logical index in the declared transport"

checkEquations :: DataCon -> DataCon -> DataCon -> Name -> MatchGroup GhcRn (LHsExpr GhcRn) -> Either String ()
checkEquations zero succCon refl owner (MG{mg_alts = L _ alternatives}) = do
    clauses <- traverse simpleClause alternatives
    (base, predecessor, step) <- case clauses of
        [([z], base), ([s], step)]
            | Just (zName, []) <- conPattern z
            , zName == dataConName zero
            , Just (sName, [L _ (VarPat _ (L _ predecessor))]) <- conPattern s
            , sName == dataConName succCon ->
                Right (base, predecessor, step)
        _ -> Left "expected exhaustive Zero and Succ predecessor alternatives"
    require "base must return Refl" (varExpr base == Just (dataConName refl))
    case unLoc (stripParensLHsExpr step) of
        HsCase _ scrutinee (MG{mg_alts = L _ [alt]}) -> do
            (fun, operand) <- case unLoc (stripParensLHsExpr scrutinee) of
                HsApp _ f arg -> Right (f, arg)
                _ -> Left "expected the recursive proof call"
            require "recursive call does not name this declaration" (varExpr fun == Just owner)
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

simpleClause :: LMatch GhcRn (LHsExpr GhcRn) -> Either String ([LPat GhcRn], LHsExpr GhcRn)
simpleClause (L _ Match{m_pats = L _ pats, m_grhss = GRHSs _ grhss (L _ EmptyLocalBinds{})}) =
    case grhss of
        L _ (GRHS _ [] rhs) NE.:| [] -> Right (pats, rhs)
        _ -> Left "guards or multiple results"
simpleClause _ = Left "local bindings are outside the fragment"

conPattern :: LPat GhcRn -> Maybe (Name, [LPat GhcRn])
conPattern (L _ (ParPat _ pat)) = conPattern pat
conPattern (L _ ConPat{pat_con = L _ (WithUserRdr _ con), pat_args = PrefixCon _ fields}) = Just (con, fields)
conPattern _ = Nothing

varExpr :: LHsExpr GhcRn -> Maybe Name
varExpr e = case unLoc (stripParensLHsExpr e) of
    HsVar _ (L _ (WithUserRdr _ name)) -> Just name
    _ -> Nothing

require :: String -> Bool -> Either String ()
require message condition = unless condition (Left message)
