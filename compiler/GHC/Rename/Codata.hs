{-# LANGUAGE TypeFamilies #-}

module GHC.Rename.Codata (expandCodata) where

import GHC.Prelude

import GHC.Data.FastString (fsLit)
import GHC.Hs
import qualified GHC.LanguageExtensions as LangExt
import GHC.Tc.Errors.Types (TcRnMessage(..))
import GHC.Tc.Utils.Monad (RnM, failAt, xoptM)
import GHC.Types.Basic (Origin(FromSource))
import GHC.Types.Name.Occurrence (dataName, occNameString, varName)
import GHC.Types.Name.Reader (RdrName, mkUnqual, rdrNameOcc)
import GHC.Types.SourceText (SourceText(..))
import GHC.Types.SrcLoc
import GHC.Utils.Outputable

import Control.Monad (unless)
import Data.Foldable (toList)
import Data.List (nub)
import Data.Maybe (mapMaybe)

{- Note [Lowering codata observations]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A data declaration with observation signatures uses one lifted constructor.
Each constructor field holds one observation. The constructor name contains
a character sequence that source cannot use as a constructor identifier.
An observation matches this constructor and returns its field. The match
demands the receiver. The other fields remain lazy, including with StrictData.

A complete set of copattern equations constructs this value. Each observation
body is delayed in its own field and binds its own producer arguments.
This gives the source forms an ordinary Haskell meaning for seq and bottom.
It introduces no eta rule for codata and asserts no productivity verdict.
Use the coinductive datatype mark when checking positivity, sized corecursion
and logical finiteness. See Note [Coinductive datatypes and future SizedTypes]
in GHC.Tc.Gen.Totality.

The surface form follows coinductive records in Agda. For index-specific
observations and copatterns see Ostermann and Jabs, ESOP 2018,
"Dualizing Generalized Algebraic Data Types by Matrix Transposition".
-}

-- | Expand observations and copattern equations in one declaration group.
expandCodata :: HsGroup GhcPs -> RnM (HsGroup GhcPs)
expandCodata group@HsGroup { hs_valds = ValBinds val_ann val_decls } = do
  enabled <- xoptM LangExt.GAcoDTs
  if not enabled then pure group else do
    strict_data <- xoptM LangExt.StrictData
    (tycl_groups, codata_decls) <- fmap unzip $ mapM (expandGroup strict_data) (hs_tyclds group)
    let (observations, generated_binds) = unzip (concat codata_decls)
    val_decls' <- mapM (expandProducer (concat observations)) val_decls
    pure group { hs_tyclds = tycl_groups
               , hs_valds = ValBinds val_ann (concat generated_binds ++ val_decls') }
  where
    expandGroup strict_data tycl_group = do
      (decls, infos) <- fmap unzip $ mapM (expandDecl strict_data) (group_tyclds tycl_group)
      pure (tycl_group { group_tyclds = decls }, concat infos)
expandCodata group = pure group

-- | An observer identifies the storage constructor and all observers of its type.
type Observation = (RdrName, (RdrName, [RdrName]))

-- | Replace observer declarations by a lazy product and projections.
expandDecl :: Bool -> LTyClDecl GhcPs
           -> RnM (LTyClDecl GhcPs, [([Observation], [ValBind GhcPs GhcPs])])
expandDecl strict_data (L loc decl@DataDecl
  { tcdLName = owner, tcdTyVars = params
  , tcdDataDefn = defn@HsDataDefn { dd_cons = DataTypeCons False constructors } })
  | observations@(_:_) <- mapMaybe observation constructors = do
      let owner_name = unLoc owner
          names = map (unLoc . fst) observations
          storage = mkUnqual dataName (fsLit ("$GAcoDT:" ++ occNameString (rdrNameOcc owner_name)))
          strictness = if strict_data then SrcLazy else NoSrcStrict
      unless (length names == length (nub names)) $
        invalidCodata (locA loc) (text "Codata observations must have distinct names.")
      fields <- mapM (observationField owner_name (hsExplicitLTyVarNames params)) observations
      let storage_con = L (noAnnSrcSpan (locA loc)) ConDeclH98
            { con_ext = noExtField, con_name = L (getLoc owner) storage
            , con_modifiers = [], con_telescope = [], con_doc = Nothing
            , con_args = PrefixCon noExtField
                [ (hsPlainTypeField field) { cdf_bang = strictness } | field <- fields ] }
          decl' = L loc decl { tcdDataDefn = defn { dd_cons = DataTypeCons False [storage_con] } }
          mark = VbSig (L loc (CoinductiveSig (noAnn, NoSourceText) owner))
          projections = concat (zipWith (mkObservation storage (length names)) [0..] observations)
      pure (decl', [([(name, (storage, names)) | name <- names], mark : projections)])
  where
    observation (L _ con@ConDeclGADT { con_names = names })
      | [name] <- toList names, Just sig <- codataObservationSig con = Just (name, sig)
    observation _ = Nothing
expandDecl _ decl = pure (decl, [])

-- | Extract the field type from a uniform observation signature.
observationField :: RdrName -> [RdrName] -> (LocatedN RdrName, LHsSigType GhcPs)
                 -> RnM (LHsType GhcPs)
observationField owner params (name, sig)
  | HsSig { sig_bndrs = HsOuterImplicit {}, sig_body = body } <- unLoc sig
  , HsFunTy _ (HsModifiedFunArr _ [] (HsStandardArr _)) receiver result <- unLoc (stripParens body)
  , Just (receiver_name, args) <- typeApplication receiver []
  , owner == receiver_name, Just params == traverse typeVariable args = pure result
  | otherwise = invalidCodata (getLocA sig) $
      text "Observation" <+> quotes (ppr name) <+>
      text "must take the fully applied codata type with its declared parameters as its first argument."
  where
    typeApplication ty args = case unLoc (stripParens ty) of
      HsAppTy _ fun arg -> typeApplication fun (arg : args)
      HsTyVar _ _ name -> Just (unLoc name, args)
      _ -> Nothing
    typeVariable ty = case unLoc (stripParens ty) of
      HsTyVar _ _ arg -> Just (unLoc arg)
      _ -> Nothing
    stripParens (L _ (HsParTy _ body)) = stripParens body
    stripParens ty = ty

-- | Make a signature and a selector for one field of the private constructor.
mkObservation :: RdrName -> Int -> Int -> (LocatedN RdrName, LHsSigType GhcPs)
              -> [ValBind GhcPs GhcPs]
mkObservation storage count selected (obs, sig) =
  [ VbSig (L loc (TypeSig (noAnn, []) [] [obs] (mkHsWildCardBndrs sig)))
  , VbBind (mkSimpleGeneratedFunBind (locA loc) (unLoc obs) (L loc [receiver]) (var result)) ]
  where
    loc = noAnnSrcSpan (locA (getLoc obs))
    result = mkUnqual varName (fsLit "$observation")
    receiver = L loc ConPat
      { pat_con_ext = noExtField, pat_con = noLocA storage
      , pat_args = PrefixCon noExtField
          [ if i == selected then varPat result else noLocA (WildPat noExtField)
          | i <- [0 .. count - 1] ] }

-- | Check a producer's observation coverage before making its constructor call.
expandProducer :: [Observation] -> ValBind GhcPs GhcPs -> RnM (ValBind GhcPs GhcPs)
expandProducer observations (VbBind (L loc fun@FunBind
  { fun_id = producer, fun_matches = MG { mg_alts = L _ matches } }))
  | first_observer:_ <- mapMaybe observer matches = do
      (storage, members) <- case [owner | (name, owner) <- observations, name == first_observer] of
        [owner] -> pure owner
        _ -> invalidCodata (locA loc) $
          text "Copattern requires a unique observation declared in this declaration group:" <+> ppr first_observer
      alternatives <- mapM parseMatch matches
      let names = map fst alternatives
      unless (all (`elem` members) names) $
        invalidCodata (locA loc) $ text "Copatterns for a producer must use observations of the same codata type."
      unless (length names == length (nub names)) $
        invalidCodata (locA loc) $ text "A producer cannot define an observation twice."
      let arity = case alternatives of
            (_, (pats, _)) : _ -> length (unLoc pats)
            [] -> 0
          args = [mkUnqual varName (fsLit ("$copattern" ++ show i)) | i <- [1..arity]]
      slots <- mapM (slot alternatives args) members
      let pats = L loc [noLocA (LazyPat noAnn (varPat arg)) | arg <- args]
          match = mkSimpleMatch (mkPrefixFunRhs producer noAnn) pats (mkHsApps (var storage) slots)
          fun' = fun { fun_matches = mkMatchGroup FromSource noAnn (L loc [match]) }
      pure (VbBind (L loc fun'))
  where
    observer (L _ Match { m_ctxt = FunRhs { mc_an = ann } })
      | Just (AnnCopattern name _ _) <- afr_copattern ann = Just (unLoc name)
    observer _ = Nothing

    parseMatch match@(L match_loc Match { m_pats = pats, m_grhss = grhss }) =
      case observer match of
        Nothing -> invalidCodata (locA match_loc) $
          text "A producer cannot mix ordinary equations and copattern equations."
        Just name
          | all variablePattern (unLoc pats), Just rhs <- unguardedRhs grhss -> pure (name, (pats, rhs))
          | otherwise -> invalidCodata (locA match_loc) $
              text "A copattern equation requires variable arguments and an unguarded right-hand side."

    variablePattern (L _ VarPat{}) = True
    variablePattern (L _ WildPat{}) = True
    variablePattern _ = False

    slot alternatives args name = case lookup name alternatives of
      Nothing -> invalidCodata (locA loc) $ text "Missing copattern for observation" <+> quotes (ppr name)
      Just (pats, rhs)
        | length (unLoc pats) == length args -> pure (mkHsApps (mkHsLam pats rhs) (map var args))
        | otherwise -> invalidCodata (getLocA pats) $ text "Copattern equations for a producer must have the same arity."
expandProducer _ binding = pure binding

-- | Refer to a producer argument or a generated constructor.
var :: RdrName -> LHsExpr GhcPs
var = noLocA . mkHsVar . noLocA

-- | Bind an argument of a generated function.
varPat :: RdrName -> LPat GhcPs
varPat = noLocA . VarPat noExtField . noLocA

-- | Report an invalid codata declaration or equation at its source location.
invalidCodata :: SrcSpan -> SDoc -> RnM a
invalidCodata loc = failAt loc . TcRnInvalidGAcoDT
