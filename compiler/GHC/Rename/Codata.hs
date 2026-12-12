{-# LANGUAGE TypeFamilies #-}

module GHC.Rename.Codata (expandCodata) where

import GHC.Prelude

import GHC.Builtin.WiredIn.Types (eqTyCon_RDR)
import GHC.Data.FastString (fsLit)
import GHC.Hs
import qualified GHC.LanguageExtensions as LangExt
import GHC.Tc.Errors.Types (TcRnMessage(..))
import GHC.Tc.Utils.Env (isBrackLevel)
import GHC.Tc.Utils.Monad (RnM, failAt, getThLevel, newNameAt, xoptM)
import GHC.Types.Basic (Origin(FromSource))
import GHC.Types.Name.Occurrence (dataName, isTvOcc, mkOccName, occNameString, tvName, varName)
import GHC.Types.Name.Reader (RdrName, isUnqual, mkUnqual, nameRdrName, rdrNameOcc)
import GHC.Types.SourceText (SourceText(..))
import GHC.Types.SrcLoc
import GHC.Types.Var (Specificity(SpecifiedSpec))
import GHC.Utils.Outputable

import Control.Monad (unless, when)
import Data.Data (Data, cast, gmapQ)
import Data.Either (partitionEithers)
import Data.Foldable (toList)
import Data.List (nub, partition)
import Data.List.NonEmpty (NonEmpty((:|)))
import Data.Maybe (isNothing, mapMaybe)

{- Note [Lowering codata observations]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A data declaration with observation signatures uses one lifted constructor.
Each constructor field holds one observation. An explicit constructor must
declare exactly these fields and the uniform result type. Otherwise the
generated constructor name cannot occur in source as a constructor identifier.
An observation matches this constructor and returns its field. The match
demands the receiver. The other fields remain lazy, including with StrictData.

A complete set of copattern equations constructs this value. Each observation
body is delayed in its own field and binds its own producer arguments.
The producer accepts its arguments lazily. The selected equation applies
the source patterns under the module's normal Strict settings.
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
expandCodata :: HsGroup GhcPs -> RnM (HsGroup GhcPs, [(RdrName, SrcSpan)])
expandCodata group@HsGroup { hs_valds = ValBinds val_ann val_decls } = do
  enabled <- xoptM LangExt.GAcoDTs
  if not enabled then pure (group, []) else do
    strict_data <- xoptM LangExt.StrictData
    (tycl_groups, codata_decls) <- fmap unzip $ mapM (expandGroup strict_data) (hs_tyclds group)
    let (observations_by_type, generated_binds) = unzip (concat codata_decls)
        observations = concat observations_by_type
    grouped <- groupNullaryCopatterns observations val_decls
    val_decls' <- mapM (expandProducer observations) grouped
    pure (group { hs_tyclds = tycl_groups
                , hs_valds = ValBinds val_ann (concat generated_binds ++ val_decls') },
          [(observationName obs, observationResultSpan obs) | obs <- observations])
  where
    expandGroup strict_data tycl_group = do
      (decls, infos) <- fmap unzip $ mapM (expandDecl strict_data) (group_tyclds tycl_group)
      pure (tycl_group { group_tyclds = decls }, concat infos)
expandCodata group = pure (group, [])

-- | An observer identifies the storage constructor and all observers of its type.
data Observation = Observation
  { observationName :: RdrName
  , observationOwner :: RdrName
  , observationStorage :: RdrName
  , observationMembers :: [RdrName]
  , observationResultSpan :: SrcSpan
  }

-- | Replace observer declarations by a lazy product and projections.
expandDecl :: Bool -> LTyClDecl GhcPs
           -> RnM (LTyClDecl GhcPs, [([Observation], [ValBind GhcPs GhcPs])])
expandDecl strict_data (L loc decl@DataDecl
  { tcdLName = owner, tcdTyVars = params
  , tcdDataDefn = defn@HsDataDefn { dd_cons = DataTypeCons False constructors } })
  | observations@(_:_) <- mapMaybe observation constructors = do
      in_quote <- isBrackLevel <$> getThLevel
      when in_quote $
        invalidCodata (locA loc) $
          text "GAcoDTs declarations are not supported in Template Haskell declaration quotations."
      mapM_ (\(_, sig) -> do
        rejectObservationWhere sig
        rejectObservationSplices sig) observations
      let owner_name = unLoc owner
          names = map (unLoc . fst) observations
          generated = mkUnqual dataName (fsLit ("$GAcoDT:" ++ occNameString (rdrNameOcc owner_name)))
          strictness = if strict_data then SrcLazy else NoSrcStrict
      unless (length names == length (nub names)) $
        invalidCodata (locA loc) (text "Codata observations must have distinct names.")
      parameters <- case traverse hsLTyVarName (hsQTvExplicit params) of
        Just parameters -> pure parameters
        Nothing -> invalidCodata (locA loc) (text "Codata requires named datatype parameters.")
      (fields, result_spans) <- unzip <$> mapM (observationField owner_name parameters) observations
      (storage, doc, storage_fields) <-
        case [con | con <- constructors, isNothing (codataObservationSig (unLoc con))] of
          [] -> pure (L (getLoc owner) generated, Nothing, map hsPlainTypeField fields)
          [con] -> checkNamedStorage owner parameters fields con
          _ -> invalidCodata (locA loc) $
            text "A codata declaration can have only one explicitly named constructor."
      let storage_con = L (noAnnSrcSpan (locA loc)) ConDeclH98
            { con_ext = noExtField, con_name = storage
            , con_modifiers = [], con_telescope = [], con_doc = doc
            , con_args = PrefixCon noExtField
                [ field { cdf_bang = strictness } | field <- storage_fields ] }
          decl' = L loc decl { tcdDataDefn = defn { dd_cons = DataTypeCons False [storage_con] } }
          mark = VbSig (L loc (CoinductiveSig (noAnn, NoSourceText) owner))
          projections = concat (zipWith (mkObservation (unLoc storage) (length names)) [0..] observations)
      let infos = [Observation name owner_name (unLoc storage) names sp
                  | (name, sp) <- zip names result_spans]
      pure (decl', [(infos, mark : projections)])
  where
    observation (L _ con@ConDeclGADT { con_names = names })
      | [name] <- toList names, Just sig <- codataObservationSig con = Just (name, sig)
    observation _ = Nothing
expandDecl _ decl = pure (decl, [])

-- | Report block-local types at their declaration. See whereConDecl in
-- GHC.Parser.PostProcess for the wrapper it gives to an observation.
rejectObservationWhere :: LHsSigType GhcPs -> RnM ()
rejectObservationWhere (L _ HsSig { sig_body = L _ (XHsType
    (HsTypeLet (let_kw, _) _ _ (binding :| _) _)) })
  | not (isGoodSrcSpan (getEpTokenSrcSpan let_kw)) =
      invalidCodata (getLocA binding) $
        text "Type declarations inside a codata observation block are not supported." $$
        text "Use a top-level type synonym."
rejectObservationWhere _ = pure ()

-- | Reject a written type splice before its signature is copied into storage.
-- Renaming both copies would run the splice twice.
rejectObservationSplices :: Data a => a -> RnM ()
rejectObservationSplices node
  | Just (L loc HsSpliceTy{}) <- (cast node :: Maybe (LHsType GhcPs)) =
      invalidCodata (locA loc) $
        text "Type splices and quasiquotes in codata observation signatures are not supported." $$
        text "Use a top-level type synonym."
  | otherwise = sequence_ (gmapQ rejectObservationSplices node)

-- | Validate an explicitly named codata constructor against its observations.
checkNamedStorage :: LocatedN RdrName -> [RdrName] -> [LHsType GhcPs] -> LConDecl GhcPs
                  -> RnM (LocatedN RdrName, Maybe (LHsDoc GhcPs), [HsConDeclField GhcPs])
checkNamedStorage owner params fields (L loc decl)
  | ConDeclGADT { con_names = names, con_modifiers = []
                , con_outer_bndrs = L _ HsOuterImplicit{}, con_telescope = []
                , con_g_args = PrefixConGADT _ args, con_res_ty = result
                , con_doc = doc } <- decl
  , [name] <- toList names = do
      unless (samePlainType (mkHsAppTys (tyVar (unLoc owner)) (map tyVar params)) result) $
        invalidCodata (getLocA result) $
          text "A named codata constructor must return the codata type with its declared parameters in order."
      unless (length args == length fields && and (zipWith sameField args fields)) $
        invalidCodata (locA loc) $
          text "A named codata constructor must have one plain field for each observation, with matching types in observation order."
      pure (name, doc, args)
  | otherwise = invalidCodata (locA loc) $
      text "A named codata constructor requires a single prefix name and implicit quantification."
  where
    sameField CDF{ cdf_type = slot, cdf_unpack = NoSrcUnpack, cdf_bang = NoSrcStrict
                 , cdf_multiplicity = HsModifiedFunArr _ [] (HsStandardArr _) } obs =
      samePlainType slot obs
    sameField _ _ = False
    tyVar name = noLocA (HsTyVar noAnn NotPromoted (noLocA name))

-- | Compare the permitted uniform constructor types before renaming.
-- Ignore parentheses. Require both types to have the same source names.
samePlainType :: LHsType GhcPs -> LHsType GhcPs -> Bool
samePlainType lhs rhs = case (unLoc lhs, unLoc rhs) of
  (HsParTy _ ty, _) -> samePlainType ty rhs
  (_, HsParTy _ ty) -> samePlainType lhs ty
  (HsTyVar _ promoted1 name1, HsTyVar _ promoted2 name2) ->
    promoted1 == promoted2 && unLoc name1 == unLoc name2
  (HsAppTy _ fun1 arg1, HsAppTy _ fun2 arg2) ->
    samePlainType fun1 fun2 && samePlainType arg1 arg2
  (HsFunTy _ (HsModifiedFunArr _ [] (HsStandardArr _)) arg1 res1,
   HsFunTy _ (HsModifiedFunArr _ [] (HsStandardArr _)) arg2 res2) ->
    samePlainType arg1 arg2 && samePlainType res1 res2
  (HsListTy _ ty1, HsListTy _ ty2) -> samePlainType ty1 ty2
  (HsTupleTy _ HsBoxedOrConstraintTuple tys1, HsTupleTy _ HsBoxedOrConstraintTuple tys2) ->
    length tys1 == length tys2 && and (zipWith samePlainType tys1 tys2)
  _ -> False

{- Note [Index refinements in codata observations]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A refined receiver C ('Succ n) a gives the hidden field the type
forall n. i ~ 'Succ n => result, where i is the datatype parameter.
The observer supplies the equality by matching the constructor at its
declared receiver type. All other receiver arguments must be the corresponding
datatype parameters. A variable in one of those arguments is already in scope
and does not need a new forall if it also occurs beneath the promoted constructor.

A witness can use the same spelling as i. In that case bind a fresh carrier
before it can shadow i. The field type has the following form if the witness
is also named i.

  forall carrier. carrier ~ i => forall i. carrier ~ 'Succ i => result

The first equality refers to the datatype parameter. The second refers to
the witness. Keep the written result under its original quantifiers. Thus a
quantifier inside the result can still shadow a witness without changing
either equality.
-}

-- | Construct storage for a uniform or a singly refined observation.
observationField :: RdrName -> [RdrName] -> (LocatedN RdrName, LHsSigType GhcPs)
                 -> RnM (LHsType GhcPs, SrcSpan)
observationField owner params (name, sig)
  | HsSig { sig_bndrs = HsOuterImplicit {}, sig_body = body } <- unLoc sig
  , HsFunTy _ (HsModifiedFunArr _ [] (HsStandardArr _)) receiver result <- unLoc (stripParens body)
  , (HsTyVar _ NotPromoted receiver_name, args) <- typeApplication receiver []
  , owner == unLoc receiver_name, length params == length args =
      case [(parameter, arg) | (parameter, arg) <- zip params args
                             , typeVariable arg /= Just parameter] of
        [] -> pure (result, getLocA result)
        [(index, arg)]
          | (HsTyVar _ IsPromoted _, index_args) <- typeApplication arg []
          , Just variables <- traverse typeVariable index_args
          , length variables == length (nub variables) -> do
              gadts <- xoptM LangExt.GADTs
              families <- xoptM LangExt.TypeFamilies
              unless (gadts || families) $
                invalidCodata (getLocA sig) $
                  text "A refined observation requires GADTs or TypeFamilies."
              let uniform = filter (/= index) params
              field <- refinedField index arg (filter (`notElem` uniform) variables) result
              pure (field, getLocA result)
        _ -> invalidReceiver
  | otherwise = invalidReceiver
  where
    invalidReceiver = invalidCodata (getLocA sig) $
      text "Observation" <+> quotes (ppr name) <+>
      text "must take the fully applied codata type as its first argument." $$
      text "Use the declared parameters in order. One parameter may be refined by a promoted constructor applied to distinct type variables."

    typeApplication ty args = case unLoc (stripParens ty) of
      HsAppTy _ fun arg -> typeApplication fun (arg : args)
      ty_head -> (ty_head, args)
    typeVariable ty = case unLoc (stripParens ty) of
      HsTyVar _ NotPromoted (L _ tv)
        | isUnqual tv, isTvOcc (rdrNameOcc tv) -> Just tv
      _ -> Nothing
    stripParens (L _ (HsParTy _ body)) = stripParens body
    stripParens ty = ty

-- | Add the equality premise to a stored observation. When the witness
-- shadows the index, first bind a fresh carrier for the index.
refinedField :: RdrName -> LHsType GhcPs -> [RdrName] -> LHsType GhcPs -> RnM (LHsType GhcPs)
refinedField index target witnesses result = do
  -- Exact binders keep their source spelling in scope without reporting
  -- name shadowing for a binder that the compiler introduces.
  binders <- mapM (newBinder . rdrNameOcc) witnesses
  if index `elem` witnesses
    then do
      carrier <- newBinder (mkOccName tvName "$codataIndex")
      pure (quantify [carrier] (qualified carrier (tyVar index) (slot binders carrier)))
    else pure (slot binders index)
  where
    newBinder occ = nameRdrName <$> newNameAt occ (getLocA target)
    slot binders carrier = quantify binders (qualified carrier target result)
    tyVar tv = L (getLoc target) (HsTyVar noAnn NotPromoted (noLocA tv))
    qualified tv rhs body = L (getLoc body) $ HsQualTy noExtField
      (L (getLoc target) (HsContext noAnn [mkHsAppTys (tyVar eqTyCon_RDR) [tyVar tv, rhs]])) body
    quantify [] body = body
    quantify tvs body = L (getLoc body) $ HsForAllTy noExtField
      (mkHsForAllInvisTele noAnn (map binder tvs)) body
    binder tv = L (getLoc target) HsTvb
      { tvb_ext = noAnn, tvb_flag = SpecifiedSpec
      , tvb_var = HsBndrVar noExtField (noLocA tv), tvb_kind = HsBndrNoKind noExtField }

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

{- Note [Nullary copatterns]
~~~~~~~~~~~~~~~~~~~~~~~~~~~
The parser keeps @hd ones = rhs@ as an ordinary function equation. The
declaration group identifies it as a copattern only when @hd@ is a local
observation and @ones@ has a unique local signature whose result names that
codata type. A variable pattern in an ordinary function is unaffected.
Parenthesized variable patterns also keep their ordinary interpretation.

Collect the nullary equations from all observations before checking producer
coverage. Ordinary equations are grouped in the parser by their leftmost
name, which is the observation here. The resulting producer uses the same
coverage check as a producer that takes arguments.
-}

-- | Group unambiguous nullary copatterns under their producer.
groupNullaryCopatterns :: [Observation] -> [ValBind GhcPs GhcPs] -> RnM [ValBind GhcPs GhcPs]
groupNullaryCopatterns [] decls = pure decls
groupNullaryCopatterns observations decls = do
  let (clauses, others) = unzip (map splitBinding decls)
      ordinary = concat others
      occupied = concat [collectHsBindBinders CollNoDictBinders bind | VbBind (L _ bind) <- ordinary]
  nullary <- collectProducers occupied (concat clauses)
  pure (ordinary ++ nullary)
  where
    signed =
      [ (unLoc name, signatureOwner (sig_body (unLoc (hswc_body wildcard))))
      | VbSig (L _ (TypeSig _ _ names wildcard)) <- decls
      , name <- names ]

    signatureOwner :: LHsType GhcPs -> Maybe RdrName
    signatureOwner (L _ node) = case node of
      HsTyVar _ NotPromoted name -> Just (unLoc name)
      HsAppTy _ fun _ -> signatureOwner fun
      HsParTy _ body -> signatureOwner body
      _ -> Nothing

    splitBinding binding@(VbBind (L loc fun@FunBind
      { fun_id = observer, fun_matches = group@MG { mg_alts = L alts_loc matches } }))
      | [owner] <- [observationOwner ob | ob <- observations, observationName ob == unLoc observer] =
          let (copatterns, ordinary) = partitionEithers (map (splitMatch observer owner) matches)
          in case ordinary of
               [] -> (copatterns, [])
               _ | null copatterns -> ([], [binding])
                 | otherwise -> (copatterns,
                     [VbBind (L loc (fun { fun_matches = group { mg_alts = L alts_loc ordinary } }))])
    splitBinding binding = ([], [binding])

    splitMatch observer owner (L loc clause@Match
      { m_ctxt = context@FunRhs
          { mc_fixity = Prefix, mc_strictness = NoSrcStrict
          , mc_an = ann@AnnFunRhs { afr_opens = [], afr_closes = [], afr_copattern = Nothing } }
      , m_pats = L pats_loc [L _ (VarPat _ producer)] })
      | let candidate = unLoc producer
      , isUnqual candidate
      , all ((/= candidate) . observationName) observations
      , [Just owner] == [target | (name, target) <- signed, name == candidate] =
          let context' = context
                { mc_fun = producer, mc_an = ann { afr_copattern = Just (AnnCopattern observer noEpTok noEpTok) } }
          in Left (producer, L loc (clause { m_ctxt = context', m_pats = L pats_loc [] }))
    splitMatch _ _ match = Right match

    collectProducers _ [] = pure []
    collectProducers occupied ((producer, clause):clauses)
      | unLoc producer `elem` occupied =
          invalidCodata (getLocA producer) $
            text "A producer cannot mix nullary copatterns with another definition."
      | otherwise = do
          let (same, rest) = partition ((== unLoc producer) . unLoc . fst) clauses
              binding = VbBind (L (getLoc clause) (mkFunBind FromSource producer (clause : map snd same)))
          (binding :) <$> collectProducers occupied rest

-- | Check a producer's observation coverage before making its constructor call.
expandProducer :: [Observation] -> ValBind GhcPs GhcPs -> RnM (ValBind GhcPs GhcPs)
expandProducer observations (VbBind (L loc fun@FunBind
  { fun_id = producer, fun_matches = MG { mg_alts = L _ matches } }))
  | first_observer:_ <- mapMaybe observer matches = do
      (storage, members) <- case [ob | ob <- observations, observationName ob == first_observer] of
        [ob] -> pure (observationStorage ob, observationMembers ob)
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
              text "A copattern equation requires variables, lazy variables, or wildcards and an unguarded right-hand side."

    variablePattern (L _ VarPat{}) = True
    variablePattern (L _ WildPat{}) = True
    variablePattern (L _ (LazyPat _ (L _ VarPat{}))) = True
    variablePattern _ = False

    slot alternatives args name = case lookup name alternatives of
      Nothing -> invalidCodata (locA loc) $ text "Missing copattern for observation" <+> quotes (ppr name)
      Just (pats, rhs)
        | null (unLoc pats), null args -> pure rhs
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
