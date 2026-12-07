-- | Strict positivity, datatype SCC analysis, and coinductive field-laziness
-- checks on Core algebraic datatypes.
-- See Note [Positivity through type families and indices] and
-- Note [Coinductive datatypes and future SizedTypes] in GHC.Tc.Gen.Totality.
module GHC.Core.Positivity
  ( PosFamEnv (..)
  , defaultPosFamEnv
  , FamReachCache
  , isAlgDataTyCon
  , compareSpanAndName
  , collectAllFams
  , closedFamilyBranches
  , assumedTrustedDepsFn
  , mkFamReachCache
  , computeDatatypeSccs
  , findNonPositiveDatatypes
  , nonPositiveTyCon
  , normaliseField
  , reachableTyConsWith
  , reachableFromTyConsWith
  , mentionsTyConsWith
  , isStrictFieldType
  , coinductiveStrictRecFields
  ) where

import GHC.Prelude

import GHC.Builtin.KnownKeys (cONSTRAINTTyConKey, tYPETyConKey)
import GHC.Builtin.WiredIn.Size (isDelayedTyCon)
import GHC.Core.Coercion.Axiom (ClosedTyFam (..), CoAxBranch, coAxBranchRHS, coAxiomBranches, fromBranches)
import GHC.Core.Size (expandDelayedBody)
import GHC.Core.DataCon
  ( DataCon, dataConEqSpecPreds, dataConFullSig, dataConImplBangs
  , dataConOrigArgTys, eqSpecPair, isBanged )
import GHC.Core.FamInstEnv (FamInstEnvs, normaliseTypeWithFuel)
import GHC.Core.Multiplicity (Scaled (..), scaledThing)
import GHC.Core.Reduction (reductionReducedType)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.FVs (tyCoVarsOfType, tyCoVarsOfTypes, tyConsOfType, tyConsOfTypes)
import GHC.Core.TyCo.Rep (Kind, Type (..))
import GHC.Core.TyCo.Subst (extendSubstInScopeSetFromSource)
import GHC.Core.TyCon
  ( Role (Nominal)
  , TyCon
  , closedFamilyTyConCoAxiom_maybe
  , closedTypeFamily_maybe
  , isAbstractTyCon
  , isAlgTyCon
  , isAssumedTrustedTyCon
  , isClassTyCon
  , isCoinductiveTyCon
  , isFamilyTyCon
  , isOpenFamilyTyCon
  , isPromotedDataCon
  , isTypeSynonymTyCon
  , tyConDataCons
  , tyConName
  , tyConResKind
  , tyConTyVars
  )
import GHC.Core.Type
  ( coreFullView
  , expandTypeSynonyms
  , getTyVar_maybe
  , isCoercionTy
  , isLiftedTypeKind
  , mkTvSubstPrs
  , mkTyVarTy
  , mkTyVarTys
  , splitAppTys
  , substTy
  , substTyWithUnchecked
  , substVarBndrs
  , tyConAppTyCon_maybe
  , typeKind
  )
import GHC.Data.Graph.Directed
  ( Node (..)
  , SCC (..)
  , flattenSCC
  , stronglyConnCompFromEdgedVerticesUniq
  )
import GHC.Types.Id (idMult)
import GHC.Types.Name
  ( Name
  , getOccName
  , isTcOcc
  , nameModule_maybe
  , nameSrcSpan
  , occNameString
  , sourceTableTermOcc
  , stableNameCmp
  , uninterpretedTermOcc
  )
import GHC.Types.Name.Env
  ( NameEnv, emptyNameEnv, extendNameEnvList, isEmptyNameEnv, lookupNameEnv
  , mkNameEnv, nonDetNameEnvElts )
import GHC.Types.Name.Set
  ( NameSet, elemNameSet, emptyNameSet, extendNameSet, extendNameSetList
  , mkNameSet, unitNameSet )
import GHC.Types.SrcLoc (SrcSpan (..))
import GHC.Types.Unique (hasKey)
import GHC.Types.Unique.Set
  ( UniqSet, emptyUniqSet, minusUniqSet, mkUniqSet, nonDetEltsUniqSet
  , unionManyUniqSets, unionUniqSets )
import GHC.Types.Var (Var, binderType, binderVar, tyVarKind, varType)
import GHC.Types.Var.Set
  ( VarSet
  , delVarSet
  , delVarSetList
  , elemVarSet
  , emptyVarSet
  , extendVarSet
  , intersectVarSet
  , isEmptyVarSet
  , minusVarSet
  , mkVarSet
  , sizeVarSet
  , unionVarSet
  , unitVarSet
  )
import GHC.Unit.Module (Module, moduleUnit)
import GHC.Utils.Misc (equalLength)

import Data.List (isPrefixOf, sortBy)
import Data.Maybe (fromMaybe, isJust)

-- | Module-local family resolution and opacity policy for positivity checking.
-- See Note [Equationless closed and uninterpreted families in positivity] in GHC.Tc.Gen.Totality.
data PosFamEnv = PosFamEnv
  { pfe_resolve       :: TyCon -> TyCon
  , pfe_is_source_imp :: Name -> Bool
  , pfe_safe_uninterp :: !NameSet
  }

-- | Conservative default 'PosFamEnv' (no local 'TyCon' refresh, no safe
-- uninterpreted families).
defaultPosFamEnv :: PosFamEnv
defaultPosFamEnv = PosFamEnv
  { pfe_resolve       = id
  , pfe_is_source_imp = const False
  , pfe_safe_uninterp = emptyNameSet
  }

-- | Sort and deduplicate names deterministically by 'stableNameCmp'.
nubSortNames :: [Name] -> [Name]
nubSortNames = dedup . sortBy stableNameCmp
  where
    dedup []       = []
    dedup [x]      = [x]
    dedup (x:y:xs)
      | x == y     = dedup (y:xs)
      | otherwise  = x : dedup (y:xs)

-- | Order source-level declarations deterministically by source span and name.
compareSpanAndName :: SrcSpan -> Name -> SrcSpan -> Name -> Ordering
compareSpanAndName sp1 nm1 sp2 nm2 =
  case compareSpan sp1 sp2 of
    EQ  -> stableNameCmp nm1 nm2
    ord -> ord
  where
    compareSpan (RealSrcSpan r1 _) (RealSrcSpan r2 _) = compare r1 r2
    compareSpan (RealSrcSpan _ _)  _                  = LT
    compareSpan _                  (RealSrcSpan _ _)  = GT
    compareSpan _                  _                  = EQ

-- | Return 'True' when @ty@ is not known to have lifted levity (for example an
-- unlifted or unboxed field type). Never panics on representation-polymorphic
-- types.
isStrictFieldType :: Type -> Bool
isStrictFieldType ty = not (isLiftedTypeKind (typeKind ty))

-- | Return the strict recursive fields of a coinductive algebraic datatype.
-- Each triple records the constructor, the 1-based source field index, and
-- the field type. A field is recursive when it reaches @tc@ or any peer in
-- the recursive datatype SCC of @tc@.
-- See Note [Coinductive datatypes and future SizedTypes] in GHC.Tc.Gen.Totality.
coinductiveStrictRecFields
  :: PosFamEnv
  -> FamReachCache
  -> FamInstEnvs
  -> NameEnv ([TyCon], NameSet)
  -> TyCon
  -> [(DataCon, Int, Type)]
coinductiveStrictRecFields pos_env fam_cache fam_envs scc_env tc
  | not (isCoinductiveTyCon tc) || isAbstractTyCon tc = []
  | otherwise =
      [ (dc, idx, field_ty)
      | dc <- tyConDataCons tc
      , (idx, Scaled _ field_ty, impl_bang) <-
          zip3 [1 :: Int ..] (dataConOrigArgTys dc) (dataConImplBangs dc)
      , isBanged impl_bang || isStrictFieldType field_ty
      , not (isDelayedField field_ty)
      , mentionsTyConsWith pos_env fam_cache fam_envs scc_names field_ty
      ]
  where
    isDelayedField ty =
      maybe False isDelayedTyCon (tyConAppTyCon_maybe (coreFullView (expandTypeSynonyms ty)))
    scc_names =
      maybe (unitNameSet (tyConName tc)) snd
            (lookupNameEnv scc_env (tyConName tc))

-- | Is @tc@ a concrete algebraic datatype (data or newtype) subject to
-- strict positivity checking?
isAlgDataTyCon :: TyCon -> Bool
isAlgDataTyCon tc =
  isAlgTyCon tc && not (isClassTyCon tc)
    && not (isAbstractTyCon tc) && not (isFamilyTyCon tc)

-- | Compute the mutually recursive algebraic datatype SCCs reachable within
-- the same unit from a seed list of 'TyCon's (covering both local and
-- same-unit imported datatypes, including @hs-boot@ cycles).
computeDatatypeSccs :: FamReachCache -> FamInstEnvs -> [TyCon] -> NameEnv ([TyCon], NameSet)
computeDatatypeSccs fam_cache fam_envs seeds = mkNameEnv
  [ (tyConName t, (ts, names))
  | scc <- stronglyConnCompFromEdgedVerticesUniq
             [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- refined_reached ]
  , let ts    = flattenSCC scc
        names = mkNameSet (map tyConName ts)
  , t <- ts
  ]
  where
    reached = go emptyNameSet (filter isAlgDataTyCon seeds)
    go _ [] = []
    go seen (t : ts)
      | tyConName t `elemNameSet` seen = go seen ts
      | otherwise =
          let next = fastNext t
          in (t, next) : go (extendNameSet seen (tyConName t)) (next ++ ts)

    -- First compute SCCs using the fast un-normalised closed-family closure.
    -- Only refine a multi-member SCC when one of its members has a family
    -- subterm or cast whose over-approximated closure hits another SCC member.
    coarse_sccs = stronglyConnCompFromEdgedVerticesUniq
      [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- reached ]
    needs_refine = mkNameEnv
      [ (tyConName t, scc_set)
      | CyclicSCC ts@(_ : _ : _) <- coarse_sccs
      , let scc_set = mkNameSet (map tyConName ts)
      , t <- ts
      , any (fieldNeedsRefine scc_set t) (conTys t)
      ]
    refined_reached
      | isEmptyNameEnv needs_refine = reached
      | otherwise =
          [ case lookupNameEnv needs_refine (tyConName t) of
              Just scc_set -> (t, refineNext scc_set t)
              Nothing      -> (t, next)
          | (t, next) <- reached
          ]

    sameUnit t t' =
      fmap moduleUnit (nameModule_maybe (tyConName t))
        == fmap moduleUnit (nameModule_maybe (tyConName t'))

    conTys t =
      [ ty
      | dc <- tyConDataCons t
      , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
      , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
      ]

    fastNext t =
      [ t'
      | t' <- nonDetEltsUniqSet $ unionManyUniqSets
                [ let ty' = expandTypeSynonyms ty
                      raw = nonDetEltsUniqSet (tyConsOfType ty')
                      fast = reachableFromTyConsSetWith fam_cache raw
                  in if any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                       then mkUniqSet (reachableTyConsWith fam_cache fam_envs ty')
                       else fast
                | ty <- conTys t
                ]
      , isAlgDataTyCon t'
      , sameUnit t t'
      ]

    fieldNeedsRefine scc_set t ty =
      let ty' = expandTypeSynonyms ty
      in any (\t' -> isAlgDataTyCon t' && t' /= t && tyConName t' `elemNameSet` scc_set)
             (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))

    refineNext scc_set t =
      [ t'
      | t' <- nonDetEltsUniqSet $ unionManyUniqSets
                [ let ty' = expandTypeSynonyms ty
                      raw = nonDetEltsUniqSet (tyConsOfType ty')
                      fast = reachableFromTyConsSetWith fam_cache raw
                      needs_norm =
                        any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                          || any (\u -> isAlgDataTyCon u && u /= t && tyConName u `elemNameSet` scc_set)
                                 (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))
                  in if needs_norm
                       then mkUniqSet (reachableTyConsWith fam_cache fam_envs ty')
                       else fast
                | ty <- conTys t
                ]
      , isAlgDataTyCon t'
      , sameUnit t t'
      ]

-- | Collect the 'TyCon's reachable from any type-family subterm or cast inside
-- a synonym-expanded type. Normalisation can add or remove a 'TyCon' only if
-- that 'TyCon' belongs to this set.
tyConsUnderFamily :: FamReachCache -> Type -> UniqSet TyCon
tyConsUnderFamily fam_cache = go
  where
    go ty = case coreFullView ty of
      TyConApp tc args
        | isFamilyTyCon tc
        -> reachableFromTyConsSetWith fam_cache
             (tc : nonDetEltsUniqSet (tyConsOfTypes args))
        | otherwise
        -> unionManyUniqSets (map go args)
      AppTy f a -> go f `unionUniqSets` go a
      FunTy _ _ w a b -> go w `unionUniqSets` go a `unionUniqSets` go b
      ForAllTy _ bndr body -> go (binderType bndr) `unionUniqSets` go body
      DepFunTy _ b body -> go (varType b) `unionUniqSets` go (idMult b) `unionUniqSets` go body
      ExistsTy _ tv body -> go (varType tv) `unionUniqSets` go body
      DepDictTy b body -> go (varType b) `unionUniqSets` go body
      CastTy t co ->
        go t `unionUniqSets`
          reachableFromTyConsSetWith fam_cache (nonDetEltsUniqSet (tyConsOfType (CoercionTy co)))
      TermAppTy _ arg -> go arg
      ClassAppTy _ insts dict operand kind ->
        unionManyUniqSets (map go (dict : operand : kind : insts))
      _ -> emptyUniqSet

-- | Collect all @TRUSTED@-assumed algebraic 'TyCon' names reachable from
-- each algebraic 'TyCon' (including the 'TyCon' itself), across modules
-- and package boundaries. Memoised over the supplied universe.
-- See Note [The TRUSTED pragma] in GHC.Tc.Gen.Totality.
assumedTrustedDepsFn
  :: FamReachCache -> FamInstEnvs -> NameSet -> [TyCon] -> TyCon -> [Name]
assumedTrustedDepsFn fam_cache fam_envs local_trusted_tcs universe =
  \tc -> fromMaybe (compute tc) (lookupNameEnv memo (tyConName tc))
  where
    is_assumed tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    memo = mkNameEnv [ (tyConName tc, compute tc) | tc <- universe ]
    compute tc
      | not (isAlgDataTyCon tc) = []
      | otherwise = nubSortNames (go emptyNameSet [tc])
    go _ [] = []
    go seen (t : ts)
      | tyConName t `elemNameSet` seen = go seen ts
      | otherwise =
          let seen' = extendNameSet seen (tyConName t)
              here  = [ tyConName t | is_assumed t ]
              next  = [ t'
                      | dc <- tyConDataCons t
                      , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                      , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                      , let ty' = expandTypeSynonyms ty
                            raw = nonDetEltsUniqSet (tyConsOfType ty')
                            fast = reachableFromTyConsSetWith fam_cache raw
                            tcs' = if any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                                     then reachableTyConsWith fam_cache fam_envs ty'
                                     else nonDetEltsUniqSet fast
                      , t' <- tcs'
                      , isAlgDataTyCon t'
                      , not (tyConName t' `elemNameSet` seen')
                      ]
          in here ++ go seen' (next ++ ts)

-- | Is a TyCon not strictly positive? Local and same-unit imported datatypes
-- share one SCC graph so cross-module @hs-boot@ cycles are detected. Any
-- TyCon discovered later (for example through synonym or family expansion)
-- computes its SCC on demand. The table is lazy, so each TyCon in the
-- universe is analysed at most once.
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
nonPositiveTyCon :: PosFamEnv -> FamReachCache -> FamInstEnvs -> Module -> NameSet -> NameSet
                 -> NameEnv ([TyCon], NameSet) -> [TyCon] -> TyCon -> Bool
nonPositiveTyCon pos_env fam_cache fam_envs this_mod local_trusted_tcs local_non_pos scc_env universe = \tc ->
  fromMaybe (compute tc) (lookupNameEnv memo (tyConName tc))
  where
    is_assumed_trusted tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    memo = mkNameEnv [ (tyConName tc, compute tc) | tc <- universe ]
    -- Lazily cache per-TyCon eq-spec cleanliness across all members of each SCC.
    eq_specs_memo = mkNameEnv
      [ ( tyConName m
        , not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names)
                   (concatMap dataConEqSpecPreds (tyConDataCons m)))
        )
      | (scc_members, scc_names) <- nonDetNameEnvElts scc_env
      , m <- scc_members
      ]
    compute tc
      | is_assumed_trusted tc = False
      | isLocal tc = tyConName tc `elemNameSet` local_non_pos
      | not (isAlgDataTyCon tc) = False
      | otherwise =
          let (scc_names, eq_clean) = sccOf tc
          in not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names tc)

    isLocal tc = nameModule_maybe (tyConName tc) == Just this_mod
    sccOf tc = case lookupNameEnv scc_env (tyConName tc) of
      Just (_, nms) -> (nms, eq_specs_memo)
      Nothing ->
        let (ms, nms) = fromMaybe ([tc], unitNameSet (tyConName tc))
                          (lookupNameEnv (computeDatatypeSccs fam_cache fam_envs [tc]) (tyConName tc))
        in (nms, mkEqSpecsClean pos_env fam_cache fam_envs ms nms)

-- | Lazily compute, for each member of a datatype SCC, whether its GADT
-- equality specs avoid reaching any member of the SCC or any opaque family.
mkEqSpecsClean :: PosFamEnv -> FamReachCache -> FamInstEnvs -> [TyCon] -> NameSet -> NameEnv Bool
mkEqSpecsClean pos_env fam_cache fam_envs scc_members scc_names = mkNameEnv
  [ ( tyConName m
    , not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names)
               (concatMap dataConEqSpecPreds (tyConDataCons m)))
    )
  | m <- scc_members
  ]

-- | Find the data and newtype declarations of the module that contain a
-- non-strictly-positive recursive occurrence, including mutual recursion
-- across @hs-boot@ files within the same unit.
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
findNonPositiveDatatypes :: PosFamEnv -> FamInstEnvs -> Module -> NameSet -> [TyCon] -> [TyCon]
findNonPositiveDatatypes pos_env fam_envs this_mod local_trusted_tcs tcs =
  [ tc
  | tc <- sortBy (\a b -> compareSpanAndName (nameSrcSpan (tyConName a)) (tyConName a)
                                             (nameSrcSpan (tyConName b)) (tyConName b)) local_tcs
  , not (is_assumed_trusted tc)
  , let (scc_members, scc_names) =
          fromMaybe ([tc], unitNameSet (tyConName tc))
                    (lookupNameEnv scc_env (tyConName tc))
        eq_clean = mkEqSpecsClean pos_env fam_cache fam_envs scc_members scc_names
        -- Report a local datatype if it fails strict positivity itself, or if
        -- a non-local mutually recursive partner (via hs-boot) fails strict
        -- positivity in their shared SCC.
        fails_itself = not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names tc)
        fails_imported_partner =
          any (\m -> nameModule_maybe (tyConName m) /= Just this_mod
                     && not (is_assumed_trusted m)
                     && not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names m))
              scc_members
  , fails_itself || fails_imported_partner
  ]
  where
    is_assumed_trusted tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    -- The analysis includes generated TyCons, such as the representation
    -- TyCons of data family instances; the report leaves them out.
    local_tcs =
      [ tc
      | tc <- tcs
      , isAlgDataTyCon tc
      , nameModule_maybe (tyConName tc) == Just this_mod
      ]
    fam_cache = mkFamReachCache pos_env fam_envs local_tcs
    scc_env = computeDatatypeSccs fam_cache fam_envs local_tcs

-- | Collect all family 'TyCon's reachable from @seeds@, same-unit algebraic
-- datatype fields, and closed-family equation right-hand sides.
collectAllFams :: (TyCon -> TyCon) -> FamInstEnvs -> [TyCon] -> [TyCon]
collectAllFams resolve fam_envs = go emptyNameSet emptyNameSet []
  where
    go _ _ acc [] = acc
    go seen_d seen_f acc (tc0 : rest)
      | isFamilyTyCon tc =
          if nm `elemNameSet` seen_f
            then go seen_d seen_f acc rest
            else
              let rhs_tcs = nonDetEltsUniqSet $ unionManyUniqSets
                    [ let ty = expandTypeSynonyms (coAxBranchRHS br)
                          raw_set = tyConsOfType ty
                      in if any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
                           then tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
                           else raw_set
                    | br <- closedFamilyBranches tc
                    ]
                  more = [ t' | t' <- rhs_tcs, isFamilyTyCon (resolve t') ]
              in go seen_d (extendNameSet seen_f nm) (tc : acc) (more ++ rest)
      | isAlgDataTyCon tc
      , not (nm `elemNameSet` seen_d) =
          let u = fmap moduleUnit (nameModule_maybe nm)
              raw_tcs = nonDetEltsUniqSet $ tyConsOfTypes
                [ expandTypeSynonyms ty
                | dc <- tyConDataCons tc
                , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                ]
              more = [ t' | t' <- raw_tcs
                          , let t'' = resolve t'
                          , isFamilyTyCon t''
                            || (isAlgDataTyCon t''
                                && fmap moduleUnit (nameModule_maybe (tyConName t'')) == u) ]
          in go (extendNameSet seen_d nm) seen_f acc (more ++ rest)
      | otherwise = go seen_d seen_f acc rest
      where
        tc = resolve tc0
        nm = tyConName tc

-- | Memoised map from a closed type family 'TyCon' to the deduplicated set of
-- 'TyCon's reachable through its equations.
type FamReachCache = TyCon -> UniqSet TyCon

-- | Build a per-module closed-family reachability cache covering all closed
-- families reachable from @seeds@ and from the constructor signatures of
-- same-unit algebraic datatypes reachable from @seeds@. Each closed-family
-- equation RHS is expanded and scanned at most once.
mkFamReachCache :: PosFamEnv -> FamInstEnvs -> [TyCon] -> FamReachCache
mkFamReachCache pos_env fam_envs seeds = \tc0 ->
  let tc = pfe_resolve pos_env tc0
  in fromMaybe (reachableFromTyConsSet pos_env fam_envs [tc]) (lookupNameEnv fam_env (tyConName tc))
  where
    -- Collect initial closed families from @seeds@ and same-unit datatype fields.
    seed_fams = collectFams emptyNameSet emptyNameSet seeds []

    collectFams _ _ [] acc = acc
    collectFams seen_d seen_f (tc0 : rest) acc
      | isFamilyTyCon tc =
          if tyConName tc `elemNameSet` seen_f
            then collectFams seen_d seen_f rest acc
            else collectFams seen_d (extendNameSet seen_f (tyConName tc)) rest (tc : acc)
      | isAlgDataTyCon tc
      , not (tyConName tc `elemNameSet` seen_d) =
          let u = fmap moduleUnit (nameModule_maybe (tyConName tc))
              raw_tcs = nonDetEltsUniqSet $ tyConsOfTypes
                [ expandTypeSynonyms ty
                | dc <- tyConDataCons tc
                , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                ]
              more = [ t' | t' <- raw_tcs
                          , let t'' = pfe_resolve pos_env t'
                          , isFamilyTyCon t''
                            || (isAlgDataTyCon t''
                                && fmap moduleUnit (nameModule_maybe (tyConName t'')) == u) ]
          in collectFams (extendNameSet seen_d (tyConName tc)) seen_f (more ++ rest) acc
      | otherwise = collectFams seen_d seen_f rest acc
      where
        tc = pfe_resolve pos_env tc0

    -- Build the closed-family dependency graph once.
    fam_graph = buildGraph emptyNameSet seed_fams
    buildGraph _ [] = []
    buildGraph seen (fam0 : fams)
      | tyConName fam `elemNameSet` seen = buildGraph seen fams
      | otherwise =
          let direct = directFamTyCons pos_env fam_envs fam
              next_fams = [ tc | tc <- nonDetEltsUniqSet direct
                               , isFamilyTyCon (pfe_resolve pos_env tc)
                               , tyConName tc /= tyConName fam ]
          in (fam, direct, next_fams)
               : buildGraph (extendNameSet seen (tyConName fam)) (next_fams ++ fams)
      where
        fam = pfe_resolve pos_env fam0

    fam_sccs = stronglyConnCompFromEdgedVerticesUniq
      [ DigraphNode (fam, direct, next_fams) (tyConName fam) (map tyConName next_fams)
      | (fam, direct, next_fams) <- fam_graph
      ]

    -- Fold SCCs in reverse topological order so downstream families are already cached.
    fam_env = foldl' addScc emptyNameEnv fam_sccs
      where
        addScc env scc =
          let members = flattenSCC scc
              combined = unionManyUniqSets $
                [ mkUniqSet [fam] `unionUniqSets` direct
                | (fam, direct, _) <- members ]
                ++ [ cached
                   | (_, _, nexts) <- members
                   , nxt <- nexts
                   , Just cached <- [lookupNameEnv env (tyConName nxt)]
                   ]
          in extendNameEnvList env [ (tyConName fam, combined) | (fam, _, _) <- members ]

-- | Direct 'TyCon's mentioned by the equations of a closed type family.
directFamTyCons :: PosFamEnv -> FamInstEnvs -> TyCon -> UniqSet TyCon
directFamTyCons pos_env fam_envs fam =
  unionManyUniqSets
    [ let raw_set = tyConsOfType ty
      in if any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
           then tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
           else raw_set
    | branch <- closedFamilyBranchesWith pos_env fam
    , let ty = expandTypeSynonyms (coAxBranchRHS branch)
    ]

-- | Normalise the type families of a constructor field.
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
normaliseField :: FamInstEnvs -> Type -> Type
normaliseField fam_envs ty =
  let ty' = expandTypeSynonyms ty
  in if any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType ty'))
       then reductionReducedType (normaliseTypeWithFuel 64 fam_envs Nominal ty')
       else ty'

-- | Normalise only if the outer head is a type family application.
whnfField :: FamInstEnvs -> Type -> Type
whnfField fam_envs ty = case splitAppTys (coreFullView ty) of
  (fun, _) | Just tc <- tyConAppTyCon_maybe (coreFullView fun)
           , isFamilyTyCon tc
           -> normaliseField fam_envs ty
  _        -> ty

-- | The TyCons that a type mentions after normalisation, including the TyCons
-- on the right-hand sides of the closed family equations that it reaches.
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
reachableTyConsWith :: FamReachCache -> FamInstEnvs -> Type -> [TyCon]
reachableTyConsWith fam_cache fam_envs ty0 =
  reachableFromTyConsWith fam_cache fam_envs
    (nonDetEltsUniqSet (tyConsOfType (normaliseField fam_envs ty0)))

-- | Cached variant of 'reachableFromTyConsSet' returning a 'UniqSet'.
reachableFromTyConsSetWith :: FamReachCache -> [TyCon] -> UniqSet TyCon
reachableFromTyConsSetWith fam_cache initial_tcs =
  unionManyUniqSets (mkUniqSet initial_tcs : [ fam_cache tc | tc <- initial_tcs, isFamilyTyCon tc ])

-- | Expand an initial list of 'TyCon's using the per-module closed-family
-- reachability cache.
reachableFromTyConsWith :: FamReachCache -> FamInstEnvs -> [TyCon] -> [TyCon]
reachableFromTyConsWith fam_cache _ initial_tcs =
  nonDetEltsUniqSet (reachableFromTyConsSetWith fam_cache initial_tcs)

-- | Set-returning uncached closed-family reachability fallback.
reachableFromTyConsSet :: PosFamEnv -> FamInstEnvs -> [TyCon] -> UniqSet TyCon
reachableFromTyConsSet pos_env fam_envs initial_tcs =
  go seen0 (concatMap familyRhss fams0) (mkUniqSet initial_tcs)
  where
    fams0 = [ tc' | tc <- initial_tcs, let tc' = pfe_resolve pos_env tc, isFamilyTyCon tc' ]
    seen0 = mkNameSet (map tyConName fams0)

    go _ [] acc = acc
    go seen (ty : tys) acc =
      let raw_set = tyConsOfType ty
          -- Closed family applications in a branch RHS are already traversed
          -- transitively via 'familyRhss', and synonyms are already expanded.
          -- Only normalise the RHS when it mentions an open family.
          tc_set
            | any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
            = tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
            | otherwise
            = raw_set
          new_tcs = nonDetEltsUniqSet (tc_set `minusUniqSet` acc)
          fams    = [ tc' | tc <- new_tcs
                          , let tc' = pfe_resolve pos_env tc
                          , isFamilyTyCon tc'
                          , not (tyConName tc' `elemNameSet` seen) ]
          seen'   = extendNameSetList seen (map tyConName fams)
      in go seen' (concatMap familyRhss fams ++ tys) (acc `unionUniqSets` tc_set)

    familyRhss fam = map (expandTypeSynonyms . coAxBranchRHS) (closedFamilyBranchesWith pos_env fam)

-- | The equations of a closed type family.
closedFamilyBranches :: TyCon -> [CoAxBranch]
closedFamilyBranches fam =
  maybe [] (fromBranches . coAxiomBranches) (closedFamilyTyConCoAxiom_maybe fam)

-- | The equations of a closed type family after refreshing local 'TyCon's.
closedFamilyBranchesWith :: PosFamEnv -> TyCon -> [CoAxBranch]
closedFamilyBranchesWith pos_env = closedFamilyBranches . pfe_resolve pos_env

-- | Is this family opaque for strict-positivity checking?
-- See Note [Equationless closed and uninterpreted families in positivity] in GHC.Tc.Gen.Totality.
isOpaqueFamilyWith :: PosFamEnv -> TyCon -> Bool
isOpaqueFamilyWith pos_env tc0 =
  let tc = pfe_resolve pos_env tc0
  in isFamilyTyCon tc
       && kindHoldsTypes (tyConResKind tc)
       && case closedTypeFamily_maybe tc of
            Just (CTF (Just _))     -> False
            Just (CTF_Scoped _ _ _) -> False
            Just (CTF Nothing)      -> isOpaqueEmptyClosed pos_env tc
            Just CTF_Abstract       -> True
            Just (CTF_BuiltIn _)    -> True
            Nothing                 -> True

-- | True if an equationless closed family ('CTF Nothing') can stand for
-- hidden equations (withheld @T:@ tables, @P1:/P2:@ placeholders, @hs-boot@
-- imports, or unverified @U:@ families).
isOpaqueEmptyClosed :: PosFamEnv -> TyCon -> Bool
isOpaqueEmptyClosed pos_env tc
  | pfe_is_source_imp pos_env nm      = True
  | isJust (sourceTableTermOcc occ)   = True
  | isSourcePairOcc occ               = True
  | isJust (uninterpretedTermOcc occ) =
      not (nm `elemNameSet` pfe_safe_uninterp pos_env)
  | otherwise                         = False
  where
    nm  = tyConName tc
    occ = getOccName nm
    isSourcePairOcc o =
      isTcOcc o && ("P1:" `isPrefixOf` occNameString o || "P2:" `isPrefixOf` occNameString o)

-- | Can a type of this kind be, or contain, the type of a value?
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
kindHoldsTypes :: Kind -> Bool
kindHoldsTypes = fst . kindHoldsTypesState emptyNameSet

-- | Variant of 'kindHoldsTypes' that threads a set of nullary algebraic
-- 'TyCon's already proven not to hold types across repeated checks.
kindHoldsTypesState :: NameSet -> Kind -> (Bool, NameSet)
kindHoldsTypesState known_safe k0 = case go emptyNameSet known_safe k0 of
  (True, _)      -> (True, known_safe)
  res@(False, _) -> res
  where
    go :: NameSet -> NameSet -> Kind -> (Bool, NameSet)
    go seen no_types k = case coreFullView k of
      TyVarTy tv -> go seen no_types (varType tv)

      TyConApp tc args
        | isTypeTc tc || isFamilyTyCon tc || isClassTyCon tc
          || isAbstractTyCon tc || isTypeSynonymTyCon tc
        -> (True, no_types)
        | isAlgTyCon tc
        -> if null args
             then if tyConName tc `elemNameSet` no_types
                    then (False, no_types)
                    else let no_types' = extendNameSet no_types (tyConName tc)
                         in anyState (conHoldsTypes seen []) no_types' (tyConDataCons tc)
             else if tyConName tc `elemNameSet` seen
                    then anyState (go seen) no_types args
                    else let seen' = extendNameSet seen (tyConName tc)
                         in anyState (conHoldsTypes seen' args) no_types (tyConDataCons tc)
        | otherwise
        -> anyState (go seen) no_types args

      AppTy f a -> orState (go seen) no_types f a

      FunTy { ft_arg = arg, ft_res = res } -> orState (go seen) no_types arg res

      ForAllTy _ bndr body -> orState (go seen) no_types (binderType bndr) body

      DepFunTy _ b body -> orState (go seen) no_types (varType b) body

      ExistsTy _ tv body -> orState (go seen) no_types (varType tv) body

      DepDictTy b body -> orState (go seen) no_types (varType b) body

      CastTy t _ -> go seen no_types t

      LitTy _ -> (False, no_types)

      CoercionTy _ -> (False, no_types)

      TermVarTy v -> go seen no_types (varType v)

      TermAppTy f arg -> orState (go seen) no_types (varType f) arg

      ClassAppTy _ insts dict operand kind ->
        anyState (go seen) no_types (dict : operand : kind : insts)

    isTypeTc tc = tc `hasKey` tYPETyConKey || tc `hasKey` cONSTRAINTTyConKey

    orState f st x y = case f st x of
      res@(True, _) -> res
      (False, st')  -> f st' y

    anyState _ st [] = (False, st)
    anyState f st (x : xs) = case f st x of
      res@(True, _) -> res
      (False, st')  -> anyState f st' xs

    conHoldsTypes :: NameSet -> [Type] -> NameSet -> DataCon -> (Bool, NameSet)
    conHoldsTypes seen' args no_types dc =
      let (univ_tvs, ex_tvs, _, _, orig_args, _) = dataConFullSig dc
          (univ_args, extra_args) = splitAt (length univ_tvs) args
          (bound_tvs, bound_args) = unzip
            [ (tv, arg) | (tv, arg) <- zip univ_tvs univ_args
                        , not (isCoercionTy arg) ]
          rem_univ_tvs = drop (length univ_args) univ_tvs
          tys_to_check
            | null bound_tvs
            = map varType rem_univ_tvs
                ++ map varType ex_tvs
                ++ map scaledThing orig_args
                ++ extra_args
            | otherwise
            = let src_fvs = tyCoVarsOfTypes (map varType rem_univ_tvs
                                             ++ map varType ex_tvs
                                             ++ map scaledThing orig_args)
                  subst0 = extendSubstInScopeSetFromSource
                             (mkTvSubstPrs (zip bound_tvs bound_args)) src_fvs
                  (subst1, rem_univ_tvs') = substVarBndrs subst0 rem_univ_tvs
                  (subst2, ex_tvs') = substVarBndrs subst1 ex_tvs
              in map varType rem_univ_tvs'
                   ++ map varType ex_tvs'
                   ++ map (substTy subst2 . scaledThing) orig_args
                   ++ extra_args
      in anyState (go seen') no_types tys_to_check

-- | Does @ty@ contain a non-family, non-synonym 'TyCon' in @rec_tcs@ outside
-- any type-family application or coercion? Normalisation cannot remove such
-- an occurrence.
hasDirectRecTyCon :: NameSet -> Type -> Bool
hasDirectRecTyCon rec_tcs = go
  where
    go ty = case coreFullView ty of
      TyConApp tc args
        | isFamilyTyCon tc || isTypeSynonymTyCon tc -> False
        | tyConName tc `elemNameSet` rec_tcs        -> True
        | otherwise                                 -> any go args
      FunTy _ _ w a b       -> go w || go a || go b
      AppTy f a             -> go f || go a
      ForAllTy _ bndr b     -> go (binderType bndr) || go b
      DepFunTy _ bndr b     -> go (varType bndr) || go (idMult bndr) || go b
      ExistsTy _ tv b       -> go (varType tv) || go b
      DepDictTy d b         -> go (varType d) || go b
      CastTy t _            -> go t
      TermAppTy _ a         -> go a
      ClassAppTy _ is d o k -> go d || go o || go k || any go is
      _                     -> False

-- | Does a type reach one of the given TyCons, or an opaque family?
mentionsTyConsWith :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameSet -> Type -> Bool
mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty
  | hasDirectRecTyCon rec_tcs ty = True
  | otherwise =
      let ty' = expandTypeSynonyms ty
      in hasDirectRecTyCon rec_tcs ty'
           || let fast = nonDetEltsUniqSet $
                    reachableFromTyConsSetWith fam_cache (nonDetEltsUniqSet (tyConsOfType ty'))
              in any (\tc -> tyConName tc `elemNameSet` rec_tcs || isOpaqueFamilyWith pos_env tc || isOpenFamilyTyCon tc) fast
                   && any (\tc -> tyConName tc `elemNameSet` rec_tcs || isOpaqueFamilyWith pos_env tc)
                          (reachableTyConsWith fam_cache fam_envs ty')

-- | Does a kind contain a function or quantifier arrow?
hasHigherKinded :: Kind -> Bool
hasHigherKinded k = case coreFullView k of
  FunTy {}        -> True
  ForAllTy {}     -> True
  DepFunTy {}     -> True
  TyConApp _ args -> any hasHigherKinded args
  AppTy f a       -> hasHigherKinded f || hasHigherKinded a
  CastTy t _      -> hasHigherKinded t
  _               -> False

-- | Check that every constructor of a data or newtype declaration is strictly
-- positive with respect to its mutually recursive SCC.
isStrictlyPositiveDatatype :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameEnv Bool
                           -> NameSet -> TyCon -> Bool
isStrictlyPositiveDatatype pos_env fam_cache fam_envs scc_eq_specs_clean scc_names tc
  | isDelayedTyCon tc = True
  | otherwise =
      fromMaybe True (lookupNameEnv scc_eq_specs_clean (tyConName tc))
        && go_dcs emptyNameSet (tyConDataCons tc)
  where
    go_dcs _ [] = True
    go_dcs safe0 (dc : dcs) = case strictlyPositiveCon safe0 dc of
      (True, safe1) -> go_dcs safe1 dcs
      (False, _)    -> False

    strictlyPositiveCon :: NameSet -> DataCon -> (Bool, NameSet)
    strictlyPositiveCon safe0 dc =
      let (_, ex_tvs, _, theta, orig_args, _) = dataConFullSig dc
          collect_risky (s, acc) tv = case kindHoldsTypesState s (tyVarKind tv) of
            (True, s')  -> (s', tv : acc)
            (False, s') -> (s', acc)
          (safe1, risky_list) = foldl' collect_risky (safe0, []) ex_tvs
          risky = mkVarSet risky_list
          hk_risky = [ tv | tv <- risky_list, hasHigherKinded (tyVarKind tv) ]
          eq_risky
            | isEmptyVarSet risky = emptyVarSet
            | otherwise =
                let theta_fvs = tyCoVarsOfTypes theta
                    arg_infos =
                      [ (ty, tyCoVarsOfType ty)
                      | arg <- orig_args
                      , let raw = scaledThing arg
                      , not (isEmptyVarSet (tyCoVarsOfType raw `intersectVarSet` risky))
                      , let ty = normaliseField fam_envs raw
                      ]
                in mkVarSet
                  [ tv
                  | tv <- risky_list
                  , tv `elemVarSet` theta_fvs
                    || any (\(ty, fvs) ->
                         tv `elemVarSet` fvs
                            && ((not (isDirectRecApp ty) && mentionsTyConsWith pos_env fam_cache fam_envs scc_names ty)
                                || (not (hasHigherKinded (tyVarKind tv))
                                    && any (`elemVarSet` fvs) hk_risky)))
                           arg_infos
                  ]
          ok = not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names) theta)
                 && all (strictlyPositiveInSet pos_env fam_cache fam_envs scc_eq_specs_clean safe1 scc_names eq_risky risky . scaledThing)
                        orig_args
      in (ok, safe1)

    isDirectRecApp ty = case tyConAppTyCon_maybe (coreFullView ty) of
      Just hd -> tyConName hd `elemNameSet` scc_names
      Nothing -> False

-- | Close a set of active type variables under constructor GADT equalities.
closeEqActive :: VarSet -> [(Type, Type)] -> VarSet
closeEqActive tvs eqs =
  let step acc (l, r)
        | not (isEmptyVarSet (tyCoVarsOfType l `intersectVarSet` acc))
          || not (isEmptyVarSet (tyCoVarsOfType r `intersectVarSet` acc))
        = acc `unionVarSet` tyCoVarsOfType l `unionVarSet` tyCoVarsOfType r
        | otherwise = acc
      tvs' = foldl' step tvs eqs
  in if sizeVarSet tvs' == sizeVarSet tvs
       then tvs
       else closeEqActive tvs' eqs

-- | Check that a type parameter @param_tv@ of a recursive algebraic datatype
-- @tc@ never occurs in a non-strictly-positive position in any constructor of
-- @tc@.
paramPositiveInTyCon :: FamInstEnvs -> NameSet -> TyCon -> Var -> Bool
paramPositiveInTyCon fam_envs rec_tcs tc param_tv =
  all check_con (tyConDataCons tc)
  where
    tc_tvs = tyConTyVars tc
    check_con dc =
      let (univ_tvs, _, eq_spec, theta, orig_args, _) = dataConFullSig dc
          inst = substTyWithUnchecked univ_tvs (mkTyVarTys tc_tvs)
          eqs = [ (inst (mkTyVarTy lhs), inst rhs)
                | spec <- eq_spec, let (lhs, rhs) = eqSpecPair spec ]
          active = closeEqActive (unitVarSet param_tv) eqs
          dc_theta = map (normaliseField fam_envs . inst) theta
          fields = map (normaliseField fam_envs . inst . scaledThing) orig_args
      in all (\t -> isEmptyVarSet (tyCoVarsOfType t `intersectVarSet` active)) dc_theta
           && all (pos_in emptyNameSet active) fields

    pos_in seen active ty0
      | isEmptyVarSet (tyCoVarsOfType ty0 `intersectVarSet` active) = True
      | otherwise = case coreFullView ty0 of
          TyVarTy _ -> True
          FunTy _ _ _ a b ->
            isEmptyVarSet (tyCoVarsOfType a `intersectVarSet` active)
              && pos_in seen active b
          DepFunTy _ bndr b ->
            isEmptyVarSet (tyCoVarsOfType (varType bndr) `intersectVarSet` active)
              && isEmptyVarSet (tyCoVarsOfType (idMult bndr) `intersectVarSet` active)
              && pos_in seen active b
          ForAllTy _ bndr b ->
            isEmptyVarSet (tyCoVarsOfType (binderType bndr) `intersectVarSet` active)
              && pos_in seen (delVarSet active (binderVar bndr)) b
          ExistsTy _ tv b ->
            isEmptyVarSet (tyCoVarsOfType (varType tv) `intersectVarSet` active)
              && pos_in seen (delVarSet active tv) b
          DepDictTy d b ->
            isEmptyVarSet (tyCoVarsOfType (varType d) `intersectVarSet` active)
              && pos_in seen active b
          CastTy t _ -> pos_in seen active t
          app@(AppTy {})
            | (fun, args) <- splitAppTys app
            , Just _ <- getTyVar_maybe fun
            -> all (\a -> isEmptyVarSet (tyCoVarsOfType a `intersectVarSet` active)
                          || isJust (getTyVar_maybe (coreFullView a))) args
          TyConApp tc' args
            | isPromotedDataCon tc'
            -> all (pos_in seen active) args
            | isDelayedTyCon tc'
            , [_, s_arg, f_arg] <- args
            -> isEmptyVarSet (tyCoVarsOfType s_arg `intersectVarSet` active)
                 && let avoid = active `unionVarSet` tyCoVarsOfType f_arg
                        (j_tv, body) = expandDelayedBody (Just fam_envs) avoid f_arg
                    in pos_in seen (delVarSet active j_tv) (normaliseField fam_envs body)
            | tyConName tc' `elemNameSet` rec_tcs || tyConName tc' `elemNameSet` seen
            -> all (pos_in seen active) args
            | isAlgDataTyCon tc'
            , let tc'_tvs = tyConTyVars tc'
            , equalLength args tc'_tvs
            -> all (pos_in seen active) args &&
               let sub_active = mkVarSet
                     [ tv | (tv, arg) <- zip tc'_tvs args
                          , not (isEmptyVarSet (tyCoVarsOfType arg `intersectVarSet` active)) ]
                   seen' = extendNameSet seen (tyConName tc')
                   check_sub dc' =
                     let (u_tvs, _, eqs', th', o_args, _) = dataConFullSig dc'
                         inst' = substTyWithUnchecked u_tvs (mkTyVarTys tc'_tvs)
                         eq_prs = [ (inst' (mkTyVarTy l), inst' r)
                                  | s <- eqs', let (l, r) = eqSpecPair s ]
                         dc_act = closeEqActive sub_active eq_prs
                         th_norm = map (normaliseField fam_envs . inst') th'
                         fs_norm = map (normaliseField fam_envs . inst' . scaledThing) o_args
                     in all (\t -> isEmptyVarSet (tyCoVarsOfType t `intersectVarSet` dc_act)) th_norm
                          && all (pos_in seen' dc_act) fs_norm
               in isEmptyVarSet sub_active || all check_sub (tyConDataCons tc')
          _ -> False

-- | Check that no 'TyCon' in 'initial_rec_tcs' occurs to the left of an arrow,
-- inside a binder kind, under a type family, or in a non-strictly-positive
-- container argument; and that no variable in @initial_risky_tvs@ occurs there
-- either. A risky variable in a strictly positive position is harmless.
-- See Note [Positivity through type families and indices] in GHC.Tc.Gen.Totality.
strictlyPositiveInSet :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameEnv Bool -> NameSet
                      -> NameSet -> VarSet -> VarSet -> Type -> Bool
strictlyPositiveInSet pos_env fam_cache fam_envs scc_eq_specs_clean safe_kinds
                      initial_rec_tcs initial_pos_tvs initial_risky_tvs ty_in =
  go True initial_rec_tcs initial_pos_tvs initial_risky_tvs ty_in
  where
    kindHolds k = fst (kindHoldsTypesState safe_kinds k)
    hasFamily ty =
      any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType (expandTypeSynonyms ty)))

    no_occ rec_tcs pos_tvs ty
      | isEmptyVarSet (tyCoVarsOfType ty `intersectVarSet` pos_tvs)
      = not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty)
      | hasFamily ty
      = let ty' = normaliseField fam_envs ty
        in isEmptyVarSet (tyCoVarsOfType ty' `intersectVarSet` pos_tvs)
             && not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty')
      | otherwise = False

    no_risk rec_tcs pos_tvs risky_tvs ty =
      let fvs = tyCoVarsOfType ty
          hit_var = not (isEmptyVarSet (fvs `intersectVarSet` pos_tvs))
                      || not (isEmptyVarSet (fvs `intersectVarSet` risky_tvs))
      in if not hit_var
           then not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty)
           else if hasFamily ty
                  then let ty' = normaliseField fam_envs ty
                           fvs' = tyCoVarsOfType ty'
                       in isEmptyVarSet (fvs' `intersectVarSet` pos_tvs)
                            && isEmptyVarSet (fvs' `intersectVarSet` risky_tvs)
                            && not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty')
                  else False

    safeAppArg rec_tcs pos_tvs risky_tvs arg
      | no_risk rec_tcs pos_tvs risky_tvs arg = True
      | no_occ rec_tcs pos_tvs arg
      , let arg' = whnfField fam_envs arg
      , Just tv <- getTyVar_maybe (coreFullView arg')
      , not (hasHigherKinded (tyVarKind tv))
      = True
      | otherwise = False

    eqSpecsSafe same_rec rec_tcs pos_tvs tc
      | same_rec
      , isEmptyVarSet pos_tvs
      , Just ok <- lookupNameEnv scc_eq_specs_clean (tyConName tc)
      = ok
      | otherwise
      = all (\dc -> let (univ_tvs, _, _, _, _, _) = dataConFullSig dc
                        outer_pos = delVarSetList pos_tvs univ_tvs
                    in all (no_occ rec_tcs outer_pos . expandTypeSynonyms) (dataConEqSpecPreds dc))
            (tyConDataCons tc)

    go same_rec rec_tcs pos_tvs risky_tvs ty0
      | no_risk rec_tcs pos_tvs risky_tvs ty0 = True
      | otherwise = case coreFullView ty0 of
          TyVarTy _ -> True
          FunTy _ _ _ a b ->
            no_risk rec_tcs pos_tvs risky_tvs a && go same_rec rec_tcs pos_tvs risky_tvs b
          DepFunTy _ bndr b ->
            no_risk rec_tcs pos_tvs risky_tvs (varType bndr)
              && no_risk rec_tcs pos_tvs risky_tvs (idMult bndr)
              && go same_rec rec_tcs pos_tvs risky_tvs b
          ForAllTy _ bndr b ->
            let tv = binderVar bndr
            in no_risk rec_tcs pos_tvs risky_tvs (binderType bndr)
                 && go same_rec rec_tcs (delVarSet pos_tvs tv) (delVarSet risky_tvs tv) b
          ExistsTy _ tv b ->
            let risky_tvs'
                  | kindHolds (varType tv) = extendVarSet risky_tvs tv
                  | otherwise              = delVarSet risky_tvs tv
            in no_risk rec_tcs pos_tvs risky_tvs (varType tv)
                 && go same_rec rec_tcs (delVarSet pos_tvs tv) risky_tvs' b
          DepDictTy d b ->
            no_risk rec_tcs pos_tvs risky_tvs (varType d) && go same_rec rec_tcs pos_tvs risky_tvs b
          CastTy t _ -> go same_rec rec_tcs pos_tvs risky_tvs t
          app@(AppTy {})
            | (fun, args) <- splitAppTys app
            -> case coreFullView fun of
                 TyVarTy _ ->
                   if no_occ rec_tcs pos_tvs fun
                     then all (safeAppArg rec_tcs pos_tvs risky_tvs) args
                     else all (no_risk rec_tcs pos_tvs risky_tvs) args
                 TyConApp tc _ | isFamilyTyCon tc ->
                   let ty1 = normaliseField fam_envs app
                   in not (ty1 `eqType` app) && go same_rec rec_tcs pos_tvs risky_tvs ty1
                 _ -> False
          TyConApp tc _
            | isFamilyTyCon tc
            -> let ty1 = normaliseField fam_envs ty0
               in not (ty1 `eqType` ty0) && go same_rec rec_tcs pos_tvs risky_tvs ty1
          TyConApp tc args
            | isPromotedDataCon tc
            -> all (go same_rec rec_tcs pos_tvs risky_tvs) args
            | isDelayedTyCon tc
            , [_, s_arg, f_arg] <- args
            -> no_risk rec_tcs pos_tvs risky_tvs s_arg
                 && let avoid = pos_tvs `unionVarSet` risky_tvs `unionVarSet` tyCoVarsOfType f_arg
                        (j_tv, body) = expandDelayedBody (Just fam_envs) avoid f_arg
                    in go same_rec rec_tcs (delVarSet pos_tvs j_tv) (delVarSet risky_tvs j_tv) body
            | isAlgDataTyCon tc
            , let tc_tvs = tyConTyVars tc
            , eqSpecsSafe same_rec rec_tcs pos_tvs tc
            -> if tyConName tc `elemNameSet` rec_tcs
                 then length args <= length tc_tvs &&
                      all (\(tv, arg) ->
                        no_risk rec_tcs pos_tvs risky_tvs arg
                          || whnfField fam_envs arg `eqType` mkTyVarTy tv
                          || (no_occ rec_tcs pos_tvs arg
                              && paramPositiveInTyCon fam_envs rec_tcs tc tv))
                          (zip tc_tvs args)
                 else equalLength args tc_tvs &&
                      all (go same_rec rec_tcs pos_tvs risky_tvs) args &&
                      let active_pos = mkVarSet
                            [ tv | (tv, arg) <- zip tc_tvs args
                                 , not (safeAppArg rec_tcs pos_tvs risky_tvs arg) ]
                          active_risky = mkVarSet
                            [ tv | (tv, arg) <- zip tc_tvs args
                                 , safeAppArg rec_tcs pos_tvs risky_tvs arg
                                 , not (no_risk rec_tcs pos_tvs risky_tvs arg) ]
                          rec_tcs' = extendNameSet rec_tcs (tyConName tc)
                          check_dc dc =
                            let (univ_tvs, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
                                inst = substTyWithUnchecked univ_tvs (mkTyVarTys tc_tvs)
                                eqs = [ (inst (mkTyVarTy lhs), inst rhs)
                                      | spec <- eq_spec, let (lhs, rhs) = eqSpecPair spec ]
                                dc_pos0 = closeEqActive active_pos eqs
                                dc_risky0 = closeEqActive active_risky eqs `minusVarSet` dc_pos0
                                dc_theta = map inst theta
                                fields = map (inst . scaledThing) orig_args
                                ex_risky = mkVarSet
                                  [ tv | tv <- ex_tvs, kindHolds (inst (tyVarKind tv)) ]
                                is_container_eq_field ty = case coreFullView ty of
                                  TyConApp hd _ -> not (tyConName hd `elemNameSet` rec_tcs')
                                  _             -> False
                                dc_ex_pos
                                  | isEmptyVarSet ex_risky = emptyVarSet
                                  | otherwise = mkVarSet
                                      [ tv
                                      | raw_field <- fields
                                      , not (isEmptyVarSet (tyCoVarsOfType raw_field `intersectVarSet` ex_risky))
                                      , let field = if hasFamily raw_field
                                                      then normaliseField fam_envs raw_field
                                                      else raw_field
                                      , is_container_eq_field field
                                      , not (no_occ rec_tcs' dc_pos0 field)
                                      , tv <- ex_tvs
                                      , tv `elemVarSet` ex_risky
                                      , tv `elemVarSet` tyCoVarsOfType field
                                      ]
                                dc_pos = dc_pos0 `unionVarSet` dc_ex_pos
                                dc_risky = dc_risky0 `minusVarSet` dc_pos
                            in all (no_risk rec_tcs' dc_pos dc_risky) dc_theta
                                 && all (go False rec_tcs' dc_pos dc_risky) fields
                      in (isEmptyVarSet active_pos && isEmptyVarSet active_risky) ||
                         all check_dc (tyConDataCons tc)
          _ -> False
