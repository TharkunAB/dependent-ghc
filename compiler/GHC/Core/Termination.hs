-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination
  ( isFiniteLogicalArgument
  , isFiniteLogicalArgumentIn
  , isFiniteLogicalArgumentWith
  , isFiniteLogicalArgumentInWith
  , isFiniteLogicalArgumentCertified
  , isFiniteLogicalFunctionBody
  , isFiniteLogicalFunctionBodyWith
  , isFiniteLogicalIndex
  , isPublishedLogicalConstructorFn
  , logicalConstructorFnSig_maybe
  , certifyLogicalResultBinds
  , LogicalLevel(..)
  , logicalLevel0
  , logicalLevel1
  , LogicalSoundnessFailure(..)
  , totalityInfoAssumesPragmas
  , checkLogicalDomainType
  , checkLogicalTypePredicative
  , checkLogicalTypeWith
    -- * Shared strict positivity core
  , PosFamEnv(..)
  , defaultLogicalPosFamEnv
  , FamReachCache
  , isAlgDataTyCon
  , isLogicalAlgOrClassTyCon
  , computeDatatypeSccs
  , computeDatatypeSccsWith
  , mkFamReachCache
  , mkFamReachCacheWith
  , mkEqSpecsClean
  , isStrictlyPositiveDatatype
  , isStrictlyPositiveDatatypeWith
  , normaliseField
  , whnfField
  , reachableTyConsWith
  , reachableFromTyConsSetWith
  , reachableFromTyConsWith
  , reachableFromTyConsSet
  , closedFamilyBranches
  , closedFamilyBranchesWith
  , isOpaqueFamilyWith
  , isOpaqueEmptyClosed
  , kindHoldsTypes
  , kindHoldsTypesState
  , hasDirectRecTyCon
  , mentionsTyConsWith
  , hasHigherKinded
  , tyConsUnderFamily
  ) where

import GHC.Prelude

import GHC.Builtin.KnownKeys (cONSTRAINTTyConKey, tYPETyConKey)
import GHC.Builtin.WiredIn.Types (manyDataConTy, unboxedUnitDataCon, unboxedUnitTy, unmatchableDataConTy)
import GHC.Core (Alt(..), AltCon(..), Bind(..), CoreExpr, CoreProgram, CoreRule(..),
                 Expr(..), collectArgsTicks, collectBinders, flattenBinds, isAutoRule,
                 isTypeArg, ltAlt, mkApps, ruleActivation)
import GHC.Core.Coercion (Role(Nominal), coercionLKind, coercionRKind, isReflCo)
import GHC.Core.Coercion.Axiom (ClosedTyFam(..), CoAxBranch, coAxBranchRHS, coAxBranchTyVars,
                                coAxiomBranches, fromBranches)
import GHC.Core.DataCon (DataCon, dataConEqSpecPreds, dataConExTyCoVars, dataConFullSig,
                         dataConInstArgTys, dataConInstOrigArgTys, dataConOrigArgTys,
                         dataConOrigResTy, dataConRepArgTys, dataConTyCon, dataConUnivTyVars,
                         dataConWorkId, eqSpecPair)
import GHC.Core.FamInstEnv (FamInstEnvs, emptyFamInstEnvs, normaliseTypeWithFuel,
                            reduceTyFamApp_maybe)
import GHC.Core.FVs (exprFreeVars)
import GHC.Core.Reduction (reductionReducedType)
import GHC.Core.TyCo.Compare (eqType, eqTypes)
import GHC.Core.TyCo.FVs (tyCoVarsOfType, tyCoVarsOfTypes, tyConsOfType, tyConsOfTypes)
import GHC.Core.TyCo.Rep (Coercion(FunCo, SubCo, TransCo, UnivCo, fco_afl, fco_afr, fco_arg,
                                   fco_ma, fco_mult, fco_res),
                          Kind, Type(..), UnivCoDeps(NoUnivCoDeps),
                          UnivCoProvenance(SubMultProv), scaledThing)
import GHC.Core.TyCo.Subst (extendSubstInScopeSetFromSource)
import GHC.Core.TyCon (TyCon, closedFamilyTyConCoAxiom_maybe, closedTypeFamily_maybe,
                       isAbstractTyCon, isAlgTyCon, isAssumedTrustedTyCon, isClassTyCon,
                       isDataFamilyTyCon, isFamilyTyCon, isLogicalResultTyCon,
                       isNamedTyConBinder, isNewTyCon, isOpenFamilyTyCon, isPrimTyCon,
                       isPromotedDataCon, isPromotedDataCon_maybe, isTcTyCon,
                       isTypeFamilyTyCon, isTypeSynonymTyCon, newTyConRhs, tyConArity,
                       tyConBinders, tyConDataCons, tyConName, tyConResKind, tyConTyVars)
import GHC.Core.Type (coreFullView, coreView, expandTypeSynonyms, getTyVar_maybe,
                      isCoercionTy, isManyTy, isNativeClosedIndexType, isOneTy, mkAppTys,
                      mkTvSubstPrs, mkTyVarTy, mkTyVarTys, mkVisFunTyManyU, splitAppTys,
                      splitFunTy_maybe, splitTyConApp_maybe, substTy, substTyWith,
                      substTyWithUnchecked, substVarBndrs, tyConAppTyCon_maybe)
import GHC.Core.Utils (applyTypeToArgs_maybe, exprType)
import GHC.Data.FastString (fsLit)
import GHC.Data.Graph.Directed (Node(..), SCC(..), flattenSCC,
                                stronglyConnCompFromEdgedVerticesUniq)
import GHC.Types.Basic (isOneShotInfo)
import GHC.Types.Id (Id, idCoreRules, idInfo, idInlinePragma, idMult, idName, idOneShotInfo,
                     isDataConWorkId, isDataConWorkId_maybe, isDataConWrapId, isExportedId,
                     isGlobalId, isJoinId, isWithheldBodyId, mkSysLocal)
import GHC.Types.Id.Info (logicalResultInfo, totalityInfo)
import GHC.Types.InlinePragma (isNeverActive, isOpaquePragma)
import GHC.Types.Name (Name, getOccName, isTcOcc, nameModule_maybe, occNameString,
                       sourceTableTermOcc, uninterpretedTermOcc)
import GHC.Types.Name.Env (NameEnv, emptyNameEnv, extendNameEnvList, isEmptyNameEnv,
                           lookupNameEnv, mkNameEnv)
import GHC.Types.Name.Set (NameSet, elemNameSet, emptyNameSet, extendNameSet,
                           extendNameSetList, mkNameSet, unitNameSet)
import GHC.Types.Tickish (tickishCounts)
import GHC.Types.Totality (TotalityInfo(..), TotalityProvenance(..), TotalityVerdict(..),
                           isEmptyTotalityAssumptions, isPluginTotalityProv)
import GHC.Types.Unique (hasKey, mkUniqueGrimilyWithTag)
import GHC.Types.Unique.Set (UniqSet, emptyUniqSet, minusUniqSet, mkUniqSet,
                             nonDetEltsUniqSet, unionManyUniqSets, unionUniqSets)
import GHC.Types.Var (Var, VarBndr(..), binderType, binderVar, isCoVar, isFUNArg,
                      isLocalId, isNonCoVarId, isTyVar, tyVarKind, varType)
import GHC.Types.Var.Env (VarEnv, emptyVarEnv, extendInScopeSet, extendVarEnv,
                          extendVarEnvList, lookupVarEnv, mkInScopeSet, uniqAway)
import GHC.Types.Var.Set (VarSet, delVarSet, delVarSetList, elemVarSet, emptyVarSet,
                          extendVarSet, extendVarSetList, intersectVarSet, isEmptyVarSet,
                          minusVarSet, mkVarSet, sizeVarSet, unionVarSet, unitVarSet)
import GHC.Unit.Module (moduleUnit)
import GHC.Utils.Misc (equalLength, splitAtList)

import Control.Monad (forM_, unless, when)
import Data.Either (isRight)
import Data.List (isPrefixOf)
import Data.Maybe (fromMaybe, isJust, isNothing)

-- | Finite values and the validated continuation used by match compilation.
data LogicalFact = FiniteValue | FiniteFallback | UncheckedValue

-- | Recognize a tree of fully applied constructors of closed types and
-- variables whose lexical binders establish the logical judgment.
-- The caller checks the ordinary Core type of the expression.
-- See Note [Finite constructor arguments].
isFiniteLogicalArgument :: (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgument = isFiniteLogicalArgumentWith (const Nothing)

-- | Like 'isFiniteLogicalArgument', and also admit saturated calls to
-- published nonrecursive constructor functions supplied by @lookup_fn@ or
-- certified in interfaces via 'logicalResultInfo'.
-- See Note [Published logical constructor functions] and
-- Note [Certified logical return values].
isFiniteLogicalArgumentWith :: (Id -> Maybe CoreExpr) -> (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgumentWith =
    isFiniteLogicalArgumentCertified (\v -> isGlobalId v && logicalResultInfo (idInfo v))

-- | Generalization of 'isFiniteLogicalArgumentWith' parameterized by the
-- predicate recognizing already-certified logical-result bindings.
-- See Note [Certified logical return values].
isFiniteLogicalArgumentCertified :: (Id -> Bool) -> (Id -> Maybe CoreExpr) -> (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgumentCertified is_certified lookup_fn in_scope expr =
    check emptyVarEnv expr
  where
    eligible_binding v =
      not (isDataConWorkId v)
      && not (isDataConWrapId v)
      && not (isWithheldBodyId v)
      && not (isOpaquePragma (idInlinePragma v))
      && not (totalityInfoAssumesPragmas (totalityInfo (idInfo v)))

    check locals value = case collectArgsTicks (not . tickishCounts) value of
      (Var v, [], _)
        | finiteValue locals v -> True
        | eligible_binding v
        , isNativeClosedIndexType (varType v)
        , is_certified v
        -> True
        | isGlobalId v
        , eligible_binding v
        , isNativeClosedIndexType (varType v)
        , Just body <- lookup_fn v
        , exprType body `eqType` varType v
        , isFiniteLogicalArgument (const False) body
        -> True
      (Var v, [Var unit], _)
        | Just FiniteFallback <- lookupVarEnv locals v
        , unit == dataConWorkId unboxedUnitDataCon -> True
      (Var worker, args, _)
        | Just con <- isDataConWorkId_maybe worker
        , let (type_args, fields) = span isTypeArg args
              actuals = [ty | Type ty <- type_args]
              univs = dataConUnivTyVars con
              res = dataConOrigResTy con
        , univs `equalLength` actuals
        , isNativeClosedIndexType
            (if null univs then res else substTyWith univs actuals res)
        , fields `equalLength` dataConRepArgTys con
        -> all (check locals) fields
           && (null univs || and (zipWith fieldType fields (dataConInstArgTys con actuals)))
      (Var fun, args@(_:_), _)
        | eligible_binding fun
        , is_certified fun
        , Just (domains, _res_ty) <- logicalConstructorFnSig_maybe (varType fun)
        , equalLength domains args
        , and (zipWith (\d a -> check locals a && exprType a `eqType` d) domains args)
        -> True
        | isGlobalId fun
        , eligible_binding fun
        , Just body <- lookup_fn fun
        , Just (domains, res_ty) <- logicalConstructorFnSig_maybe (varType fun)
        , equalLength domains args
        , and (zipWith (\d a -> check locals a && exprType a `eqType` d) domains args)
        , isFiniteLogicalFunctionBody domains res_ty body
        -> True
      (Let (Rec [(v, rhs)]) (Var result), [], _)
        | isNonCoVarId v, not (isJoinId v), result == v
        -> check (extendVarEnv locals v UncheckedValue) rhs
      (lam@Lam{}, args@(_:_), _)
        | let (binders, body) = collectBinders lam
        , equalLength binders args
        -> and (zipWith (checkLambdaArg locals) binders args)
           && check (extendVarEnvList locals [(v, FiniteValue) | v <- binders]) body
      (Let (NonRec v rhs) body, [], _)
        | isNonCoVarId v, not (isJoinId v)
        -> check (extendVarEnv locals v (bindingFact locals v rhs)) body
      (Case scrut b result alts, [], _)
        | isNonCoVarId b, not (isJoinId b)
        , Just (tc, actuals) <- splitTyConApp_maybe (varType b)
        , isNativeClosedIndexType (varType b)
        , exhaustive tc alts
        -> check locals scrut
           && exprType scrut `eqType` varType b
           && all (checkAlt tc actuals (extendVarEnv locals b FiniteValue) result) alts
      (Cast body co, [], _) | isReflCo co -> check locals body
      (Cast head_expr co, args@(_:_), _)
        | isMultiplicityWeakeningCo co
        -> check locals (mkApps head_expr args)
      _ -> False

    finiteValue locals v = case lookupVarEnv locals v of
      Just FiniteValue -> True
      Just _ -> False
      Nothing -> in_scope v

    bindingFact locals fn (Lam token body)
      | isNonCoVarId token, isOneShotInfo (idOneShotInfo token)
      , varType token `eqType` unboxedUnitTy
      , check (extendVarEnv locals token UncheckedValue) body
      , varType fn `eqType` mkVisFunTyManyU unboxedUnitTy (exprType body)
      = FiniteFallback
    bindingFact locals _ rhs
      | check locals rhs = FiniteValue
      | otherwise = UncheckedValue

    fieldType expr ty = exprType expr `eqType` scaledThing ty

    checkLambdaArg locals v arg =
      isNonCoVarId v && not (isJoinId v)
      && isNativeClosedIndexType (varType v)
      && check locals arg && exprType arg `eqType` varType v

    -- See Note [Finite constructor arguments].
    exhaustive _ [] = False
    exhaustive _ (Alt DEFAULT [] _ : alts) =
      all (isJust . alternative) alts && and (zipWith ltAlt alts (drop 1 alts))
    exhaustive tc alts = Just (tyConDataCons tc) == traverse alternative alts
    alternative (Alt (DataAlt con) _ _) = Just con
    alternative _ = Nothing

    checkAlt tc actuals locals result (Alt con fields rhs) = case con of
      DEFAULT | null fields -> checkRhs locals
      DataAlt dc
        | dataConTyCon dc == tc
        , dataConUnivTyVars dc `equalLength` actuals
        , let types = if null actuals then dataConRepArgTys dc else dataConInstArgTys dc actuals
        , equalLength fields types && and (zipWith validField fields types)
        -> checkRhs (extendVarEnvList locals [(v, FiniteValue) | v <- fields])
      _ -> False
      where
        checkRhs env = check env rhs && exprType rhs `eqType` result

    validField v field =
      isNonCoVarId v && not (isJoinId v) && varType v `eqType` scaledThing field

-- | Consult the finite values established by enclosing Core binders.
isFiniteLogicalArgumentIn :: VarEnv Bool -> CoreExpr -> Bool
isFiniteLogicalArgumentIn = isFiniteLogicalArgumentInWith (const Nothing)

-- | Consult enclosing Core binders and published nonrecursive constructor bodies.
isFiniteLogicalArgumentInWith :: (Id -> Maybe CoreExpr) -> VarEnv Bool -> CoreExpr -> Bool
isFiniteLogicalArgumentInWith lookup_fn env =
    isFiniteLogicalArgumentWith lookup_fn (fromMaybe False . lookupVarEnv env)

-- | Recognize an exported, non-withheld, non-OPAQUE binding whose type can
-- supply a published logical constructor function.
-- See Note [Published logical constructor functions].
isPublishedLogicalConstructorFn :: Id -> Bool
isPublishedLogicalConstructorFn v =
  isExportedId v
  && not (isWithheldBodyId v)
  && not (isOpaquePragma (idInlinePragma v))
  && not (totalityInfoAssumesPragmas (totalityInfo (idInfo v)))
  && isJust (logicalConstructorFnSig_maybe (varType v))

-- | Predicative universe level inferred for a type in the logical fragment (%L).
-- See Note [Logical sorts and universe stratification].
newtype LogicalLevel = LogicalLevel { unLogicalLevel :: Int }
  deriving (Eq, Ord)

-- | Small predicative level (L0): strictly positive predicative datatypes
-- and values.
logicalLevel0 :: LogicalLevel
logicalLevel0 = LogicalLevel 0

-- | First large predicative level (L1): Rank-1 polymorphic signatures and
-- type-classifying kinds over L0.
logicalLevel1 :: LogicalLevel
logicalLevel1 = LogicalLevel 1

-- | Reason why a type, datatype, or binding cannot enter the logical fragment (%L).
-- See Note [Logical sorts and universe stratification].
data LogicalSoundnessFailure
  = LogicalNonPositiveDatatype !Name
  | LogicalTrustedDatatype !Name
  | LogicalAssumedTotalBinding !Name
  | LogicalUniverseViolation !Type

-- | Report whether recorded totality evidence relies on a @TERMINATING@ or
-- @TRUSTED@ pragma or a non-core plugin verdict.
-- See Note [Logical sorts and universe stratification].
totalityInfoAssumesPragmas :: TotalityInfo -> Bool
totalityInfoAssumesPragmas info = case info of
  TotalityUnchecked    -> False
  TotalityFun v        -> verdict_assumes v
  TotalityDFunInfo v _ -> verdict_assumes v
  TotalityDefault v _  -> verdict_assumes v
  where
    verdict_assumes (VerdictTotalAssuming _)              = True
    verdict_assumes (VerdictTotal (PluginTotalityProv _)) = True
    verdict_assumes (VerdictTotalPendingBoot p ta _)      =
      isPluginTotalityProv p || not (isEmptyTotalityAssumptions ta)
    verdict_assumes _                                     = False

-- | Check that a logical domain type is a small (L0) strictly positive,
-- non-TRUSTED predicative type.
-- See Note [Logical sorts and universe stratification].
checkLogicalDomainType :: FamInstEnvs
                       -> NameSet
                       -> Type
                       -> Either LogicalSoundnessFailure ()
checkLogicalDomainType fam_envs trusted_tcs ty = do
  lvl <- checkLogicalTypeWith fam_envs trusted_tcs ty
  if lvl <= logicalLevel0
    then Right ()
    else Left (LogicalUniverseViolation ty)

-- | Check that a type is predicatively stratified (at most L1 for signatures
-- and kinds, with no Type :: Type self-typing, impredicative constructors,
-- non-positive datatypes, TRUSTED datatypes, or unexpanded open families).
-- See Note [Logical sorts and universe stratification].
checkLogicalTypePredicative :: FamInstEnvs
                            -> NameSet
                            -> Type
                            -> Either LogicalSoundnessFailure LogicalLevel
checkLogicalTypePredicative = checkLogicalTypeWith

-- | Infer the predicative universe level of a type in %L while checking
-- strict positivity (via the shared SCC/family/GADT positivity checker),
-- guarded newtypes, absence of TRUSTED datatypes, and predicative
-- stratification on demand. Fails closed on unexpanded open/opaque type
-- families, abstract datatypes, unknown type constructors, and fuel
-- exhaustion.
-- See Note [Logical sorts and universe stratification].
checkLogicalTypeWith :: FamInstEnvs
                     -> NameSet
                     -> Type
                     -> Either LogicalSoundnessFailure LogicalLevel
checkLogicalTypeWith fam_envs trusted_tcs root_ty =
    infer emptyNameSet emptyNameSet 64 root_ty
  where
    is_trusted_tc tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` trusted_tcs

    is_type_sort_tc tc =
      tc `hasKey` tYPETyConKey || tc `hasKey` cONSTRAINTTyConKey

    -- Normalise outermost type family applications (including oversaturated
    -- applications via 'splitAppTys') with a strict fuel bound, failing closed
    -- when fuel is exhausted while reduction can still make progress.
    view_type :: Int -> Type -> Either LogicalSoundnessFailure (Int, Type)
    view_type fuel ty0 =
      let ty1 = coreFullView ty0
      in case splitAppTys ty1 of
           (TyConApp tc head_args, extra_args)
             | isTypeFamilyTyCon tc
             , let all_args = head_args ++ extra_args
             , let arity = tyConArity tc
             , length all_args >= arity
             , let (sat_args, rest_args) = splitAt arity all_args
             , Just red <- reduceTyFamApp_maybe fam_envs Nominal tc sat_args ->
                 if fuel > 0
                   then view_type (fuel - 1) (mkAppTys (reductionReducedType red) rest_args)
                   else Left (LogicalUniverseViolation root_ty)
           _ -> Right (fuel, ty1)

    -- Mark which TyCon parameters are named kind parameters mentioned in a
    -- later binder's kind/type or in the result kind (for example @k@ in
    -- @Proxy :: forall k. k -> Type@ or @k1, k2@ in @(~#) :: forall k1 k2. k1 -> k2 -> TYPE ...@).
    kind_param_flags :: TyCon -> [Bool]
    kind_param_flags tc = go (tyConBinders tc)
      where
        res_fvs = tyCoVarsOfType (tyConResKind tc)
        go [] = []
        go (bndr@(Bndr tv _) : rest) =
          let later_fvs = res_fvs `unionVarSet` tyCoVarsOfTypes (map binderType rest)
          in (isNamedTyConBinder bndr && tv `elemVarSet` later_fvs) : go rest

    check_kind_predicative :: NameSet -> NameSet -> Int -> Kind
                           -> Either LogicalSoundnessFailure ()
    check_kind_predicative checked seen_fams fuel k = do
      lk <- infer checked seen_fams fuel k
      if lk <= logicalLevel1
        then Right ()
        else Left (LogicalUniverseViolation k)

    check_small_predicative :: NameSet -> NameSet -> Int -> Type
                            -> Either LogicalSoundnessFailure ()
    check_small_predicative checked seen_fams fuel t = do
      lt <- infer checked seen_fams fuel t
      if lt <= logicalLevel0
        then Right ()
        else Left (LogicalUniverseViolation t)

    check_co_endpoints :: NameSet -> NameSet -> Int -> Coercion
                       -> Either LogicalSoundnessFailure ()
    check_co_endpoints checked seen_fams fuel co = do
      check_kind_predicative checked seen_fams fuel (coercionLKind co)
      check_kind_predicative checked seen_fams fuel (coercionRKind co)

    infer :: NameSet -> NameSet -> Int -> Type -> Either LogicalSoundnessFailure LogicalLevel
    infer checked seen_fams fuel0 ty0
      | fuel0 <= 0 = Left (LogicalUniverseViolation root_ty)
      | otherwise = do
          (fuel, ty) <- view_type fuel0 ty0
          case ty of
            TyVarTy tv -> do
              lk <- infer checked seen_fams fuel (tyVarKind tv)
              Right (LogicalLevel (max 0 (unLogicalLevel lk - 1)))
            TermVarTy v -> do
              lk <- infer checked seen_fams fuel (varType v)
              Right (LogicalLevel (max 0 (unLogicalLevel lk - 1)))
            TermAppTy f arg -> do
              if totalityInfoAssumesPragmas (totalityInfo (idInfo f))
                then Left (LogicalAssumedTotalBinding (idName f))
                else do
                  lf <- infer checked seen_fams fuel (varType f)
                  la <- infer checked seen_fams fuel arg
                  if la > logicalLevel0
                    then Left (LogicalUniverseViolation ty)
                    else Right (max (LogicalLevel (max 0 (unLogicalLevel lf - 1))) la)
            ClassAppTy _ insts dict operand kind -> do
              forM_ insts $ \a -> do
                la <- infer checked seen_fams fuel a
                unless (la <= logicalLevel1) $
                  Left (LogicalUniverseViolation ty)
              check_small_predicative checked seen_fams fuel dict
              check_small_predicative checked seen_fams fuel operand
              check_kind_predicative checked seen_fams fuel kind
              Right logicalLevel0
            LitTy _ -> Right logicalLevel0
            CoercionTy co -> do
              check_co_endpoints checked seen_fams fuel co
              Right logicalLevel0
            CastTy t co -> do
              check_co_endpoints checked seen_fams fuel co
              infer checked seen_fams fuel t
            AppTy f a -> do
              lf <- infer checked seen_fams fuel f
              la <- infer checked seen_fams fuel a
              if la > logicalLevel0
                then Left (LogicalUniverseViolation ty)
                else Right (max lf la)
            FunTy _ ma mult arg res -> do
              check_small_predicative checked seen_fams fuel ma
              check_small_predicative checked seen_fams fuel mult
              la <- infer checked seen_fams fuel arg
              lr <- infer checked seen_fams fuel res
              Right (max la lr)
            DepFunTy _ b res -> do
              check_small_predicative checked seen_fams fuel (idMult b)
              lb <- infer checked seen_fams fuel (varType b)
              lr <- infer checked seen_fams fuel res
              Right (max lb lr)
            DepDictTy b res -> do
              lb <- infer checked seen_fams fuel (varType b)
              lr <- infer checked seen_fams fuel res
              Right (max lb lr)
            ForAllTy ma (Bndr tv _) body -> do
              check_small_predicative checked seen_fams fuel ma
              lk <- infer checked seen_fams fuel (tyVarKind tv)
              lb <- infer checked seen_fams fuel body
              Right (max lk lb)
            ExistsTy _ tv body -> do
              lk <- infer checked seen_fams fuel (tyVarKind tv)
              lb <- infer checked seen_fams fuel body
              Right (max lk lb)
            TyConApp tc args
              | is_type_sort_tc tc -> do
                  forM_ args $ \a -> do
                    la <- infer checked seen_fams fuel a
                    unless (la <= logicalLevel0) $
                      Left (LogicalUniverseViolation ty)
                  Right logicalLevel1
              | Just dc <- isPromotedDataCon_maybe tc -> do
                  let parent = dataConTyCon dc
                  checked' <- check_alg_or_class_tycon checked seen_fams fuel parent
                  check_tycon_args checked' seen_fams fuel ty tc args
                  Right logicalLevel0
              | isLogicalAlgOrClassTyCon tc -> do
                  checked' <- check_alg_or_class_tycon checked seen_fams fuel tc
                  check_tycon_args checked' seen_fams fuel ty tc args
                  Right logicalLevel0
              | isPrimTyCon tc -> do
                  check_tycon_args checked seen_fams fuel ty tc args
                  Right logicalLevel0
              | isTypeFamilyTyCon tc ->
                  check_stuck_type_family checked seen_fams fuel ty tc args
              | isDataFamilyTyCon tc ->
                  -- Unreduced open data family: fail closed.
                  Left (LogicalNonPositiveDatatype (tyConName tc))
              | isAbstractTyCon tc || isTcTyCon tc ->
                  -- Abstract (hs-boot) or unfinished datatype: fail closed.
                  Left (LogicalNonPositiveDatatype (tyConName tc))
              | isTypeSynonymTyCon tc ->
                  -- Unsaturated type synonym: fail closed.
                  Left (LogicalUniverseViolation ty)
              | otherwise ->
                  -- Any unrecognized TyCon fails closed.
                  Left (LogicalUniverseViolation ty)

    check_stuck_type_family :: NameSet -> NameSet -> Int -> Type -> TyCon -> [Type]
                            -> Either LogicalSoundnessFailure LogicalLevel
    check_stuck_type_family checked seen_fams fuel ty tc args =
      case closedTypeFamily_maybe tc of
        Just (CTF (Just ax)) -> do
          check_tycon_args checked seen_fams fuel ty tc args
          if tyConName tc `elemNameSet` seen_fams
            then do
              rk <- infer checked seen_fams fuel (tyConResKind tc)
              Right (LogicalLevel (max 0 (unLogicalLevel rk - 1)))
            else do
              let seen_fams' = extendNameSet seen_fams (tyConName tc)
                  branches   = fromBranches (coAxiomBranches ax)
              rk <- infer checked seen_fams' fuel (tyConResKind tc)
              branch_lvls <- mapM (\br -> do
                                     forM_ (coAxBranchTyVars br) $ \tv ->
                                       check_kind_predicative checked seen_fams' fuel (tyVarKind tv)
                                     infer checked seen_fams' fuel (coAxBranchRHS br))
                                  branches
              let base_lvl = LogicalLevel (max 0 (unLogicalLevel rk - 1))
              Right (foldl' max base_lvl branch_lvls)
        Just (CTF Nothing)
          | not (isOpaqueEmptyClosed defaultLogicalPosFamEnv tc) -> do
              check_tycon_args checked seen_fams fuel ty tc args
              rk <- infer checked seen_fams fuel (tyConResKind tc)
              Right (LogicalLevel (max 0 (unLogicalLevel rk - 1)))
        Just (CTF_BuiltIn _)
          | not (kindHoldsTypes (tyConResKind tc)) -> do
              check_tycon_args checked seen_fams fuel ty tc args
              Right logicalLevel0
        _ ->
          -- Open type families, abstract closed families (hs-boot), withheld
          -- source tables (T:f), pair placeholders, uninterpreted families
          -- (U:f), and unknown families fail closed.
          Left (LogicalUniverseViolation ty)

    check_tycon_args :: NameSet -> NameSet -> Int -> Type -> TyCon -> [Type]
                     -> Either LogicalSoundnessFailure ()
    check_tycon_args checked seen_fams fuel whole_ty tc args =
      go (kind_param_flags tc) args
      where
        go _ [] = Right ()
        go flags (arg : rest) = do
          let is_kind_param = case flags of { f : _ -> f; [] -> False }
              rest_flags    = case flags of { _ : fs -> fs; [] -> [] }
          la <- infer checked seen_fams fuel arg
          if is_kind_param
            then if la <= logicalLevel1
                   then go rest_flags rest
                   else Left (LogicalUniverseViolation whole_ty)
            else if la <= logicalLevel0
                   then go rest_flags rest
                   else Left (LogicalUniverseViolation whole_ty)

    check_alg_or_class_tycon :: NameSet -> NameSet -> Int -> TyCon
                             -> Either LogicalSoundnessFailure NameSet
    check_alg_or_class_tycon checked seen_fams fuel tc
      | is_trusted_tc tc = Left (LogicalTrustedDatatype (tyConName tc))
      | isAbstractTyCon tc || isTcTyCon tc = Left (LogicalNonPositiveDatatype (tyConName tc))
      | tyConName tc `elemNameSet` checked = Right checked
      | otherwise = do
          let fam_cache = mkFamReachCacheWith isLogicalAlgOrClassTyCon defaultLogicalPosFamEnv fam_envs [tc]
              scc_env   = computeDatatypeSccsWith isLogicalAlgOrClassTyCon fam_cache fam_envs [tc]
              (scc_members, scc_names) =
                fromMaybe ([tc], unitNameSet (tyConName tc))
                          (lookupNameEnv scc_env (tyConName tc))
              eq_clean = mkEqSpecsClean defaultLogicalPosFamEnv fam_cache fam_envs scc_members scc_names
          forM_ scc_members $ \m -> do
            when (is_trusted_tc m) $
              Left (LogicalTrustedDatatype (tyConName m))
            when_newtype_guarded (unitNameSet (tyConName m)) fuel m
            unless (isStrictlyPositiveDatatypeWith isLogicalAlgOrClassTyCon
                      defaultLogicalPosFamEnv fam_cache fam_envs eq_clean scc_names m) $
              Left (LogicalNonPositiveDatatype (tyConName m))
            -- Check universal TyVar kinds and existential TyVar/CoVar kinds
            -- against the SCC and opaque families.
            when (any (mentionsTyConsWith defaultLogicalPosFamEnv fam_cache fam_envs scc_names . varType)
                      (tyConTyVars m)) $
              Left (LogicalNonPositiveDatatype (tyConName m))
            forM_ (tyConDataCons m) $ \dc ->
              when (any (mentionsTyConsWith defaultLogicalPosFamEnv fam_cache fam_envs scc_names . varType)
                        (dataConExTyCoVars dc)) $
                Left (LogicalNonPositiveDatatype (tyConName m))
          let checked' = extendNameSetList checked (map tyConName scc_members)
          forM_ scc_members $ \m -> do
            check_kind_predicative checked' seen_fams fuel (tyConResKind m)
            forM_ (tyConTyVars m) $ \tv ->
              check_kind_predicative checked' seen_fams fuel (tyVarKind tv)
            forM_ (tyConDataCons m) $
              check_datacon_predicative checked' seen_fams fuel
            when (isNewTyCon m) $
              check_small_predicative checked' seen_fams fuel (snd (newTyConRhs m))
          Right checked'

    -- Reject unguarded recursive newtypes (for example @newtype Loop = Loop Loop@).
    when_newtype_guarded :: NameSet -> Int -> TyCon -> Either LogicalSoundnessFailure ()
    when_newtype_guarded seen fuel tc
      | not (isNewTyCon tc) = Right ()
      | otherwise = do
          let (_, rhs) = newTyConRhs tc
          (fuel', rhs') <- view_type fuel rhs
          case rhs' of
            TyConApp tc' _
              | tyConName tc' `elemNameSet` seen ->
                  Left (LogicalNonPositiveDatatype (tyConName tc))
              | isNewTyCon tc', not (isTcTyCon tc'), not (isAbstractTyCon tc') ->
                  when_newtype_guarded (extendNameSet seen (tyConName tc')) fuel' tc'
            _ -> Right ()

    check_datacon_predicative :: NameSet -> NameSet -> Int -> DataCon
                              -> Either LogicalSoundnessFailure ()
    check_datacon_predicative checked seen_fams fuel dc = do
      let (_, ex_tvs, _, theta, orig_args, _) = dataConFullSig dc
      forM_ ex_tvs $ \tv ->
        if isCoVar tv
          then check_small_predicative checked seen_fams fuel (varType tv)
          else check_small_predicative checked seen_fams fuel (tyVarKind tv)
      forM_ (dataConEqSpecPreds dc) $
        check_small_predicative checked seen_fams fuel
      forM_ theta $
        check_small_predicative checked seen_fams fuel
      forM_ orig_args $ \sfty ->
        check_small_predicative checked seen_fams fuel (scaledThing sfty)

-- | Split a monomorphic function type over closed structural domains into its
-- argument types and closed structural result type.
-- See Note [Published logical constructor functions].
logicalConstructorFnSig_maybe :: Type -> Maybe ([Type], Type)
logicalConstructorFnSig_maybe = go []
  where
    go rev_doms ty
      | Just (af, ma, mult, dom, res) <- splitFunTy_maybe ty
      , isFUNArg af
      , ma `eqType` unmatchableDataConTy
      , isManyTy mult
      , isNativeClosedIndexType dom
      = go (dom : rev_doms) res
      | not (null rev_doms)
      , isNothing (splitFunTy_maybe ty)
      , isNativeClosedIndexType ty
      = Just (reverse rev_doms, ty)
      | otherwise = Nothing

-- | Recognize a compiler-generated coercion that only weakens function arrow
-- multiplicities from 'One' to 'Many' without changing arrow flags,
-- matchability, or types.
-- See Note [Published logical constructor functions].
isMultiplicityWeakeningCo :: Coercion -> Bool
isMultiplicityWeakeningCo co
  | isReflCo co = True
  | otherwise = case co of
      SubCo inner -> isMultiplicityWeakeningCo inner
      TransCo co1 co2 ->
        isMultiplicityWeakeningCo co1 && isMultiplicityWeakeningCo co2
      FunCo { fco_afl = afl, fco_afr = afr, fco_ma = ma, fco_mult = mult
            , fco_arg = arg, fco_res = res }
        -> afl == afr && isFUNArg afl
           && isReflCo ma && isReflCo mult && isReflCo arg
           && isMultiplicityWeakeningCo res
      UnivCo SubMultProv _ lhs rhs NoUnivCoDeps
        | Just (af, ma, mult, arg, res) <- splitFunTy_maybe lhs
        , Just (af', ma', mult', arg', res') <- splitFunTy_maybe rhs
        -> af == af' && isFUNArg af
           && isOneTy mult && isManyTy mult'
           && ma `eqType` ma' && arg `eqType` arg' && res `eqType` res'
      _ -> False

-- | Check that an imported function body is a closed, nonrecursive finite
-- constructor function for the given argument domains and result type.
-- See Note [Published logical constructor functions].
isFiniteLogicalFunctionBody :: [Type] -> Type -> CoreExpr -> Bool
isFiniteLogicalFunctionBody = isFiniteLogicalFunctionBodyWith (const False)

-- | Like 'isFiniteLogicalFunctionBody', allowing calls to already-certified
-- logical-result bindings recognized by @is_certified@.
-- See Note [Certified logical return values].
isFiniteLogicalFunctionBodyWith :: (Id -> Bool) -> [Type] -> Type -> CoreExpr -> Bool
isFiniteLogicalFunctionBodyWith is_certified domains res_ty body
  | null domains || not (all isNativeClosedIndexType (res_ty : domains))
  = False
  | otherwise
  = go emptyVarEnv [] domains body
  where
    strip (Tick t e) | not (tickishCounts t)         = strip e
    strip (Cast e co) | isMultiplicityWeakeningCo co = strip e
    strip e                                          = e

    finite_in bound e =
      isFiniteLogicalArgumentCertified is_certified (const Nothing)
        (fromMaybe False . lookupVarEnv bound) e

    go bound bound_list doms expr = case strip expr of
      Let (NonRec v rhs) inner
        | isNonCoVarId v
        , not (isJoinId v)
        -> let finite = finite_in bound rhs
           in go (extendVarEnv bound v finite) (v : bound_list) doms inner
      Lam b rhs
        | dom : rest_doms <- doms
        , isNonCoVarId b
        , not (isJoinId b)
        , isManyTy (idMult b) || isOneTy (idMult b)
        , varType b `eqType` dom
        , isNativeClosedIndexType (varType b)
        -> go (extendVarEnv bound b True) (b : bound_list) rest_doms rhs
      rest -> finish bound bound_list doms rest

    finish bound bound_list rem_doms rest =
      let in_scope0 = mkInScopeSet (exprFreeVars rest `unionVarSet` mkVarSet bound_list)
          mk_dummies _ [] = []
          mk_dummies in_scope ((i, d) : ds) =
            let raw = mkSysLocal (fsLit "logical_param") (mkUniqueGrimilyWithTag 'L' i) manyDataConTy d
                fresh = uniqAway in_scope raw
            in fresh : mk_dummies (extendInScopeSet in_scope fresh) ds
          dummies = mk_dummies in_scope0 (zip [1..] rem_doms)
          bound' = extendVarEnvList bound [(d, True) | d <- dummies]
          applied = mkApps rest (map Var dummies)
      in case applyTypeToArgs_maybe (exprType rest) (map Var dummies) of
           Just applied_ty -> applied_ty `eqType` res_ty
                              && finite_in bound' applied
           Nothing -> False

-- | Certify the nonrecursive top-level bindings in a module whose bodies
-- construct hereditarily finite values over closed structural domains.
-- Runs a monotone bottom-up fixpoint so acyclic chains of local helpers and
-- floated CAFs certify cleanly while direct or mutual recursion, partial
-- branches, @TERMINATING@/@TRUSTED@ bindings, @OPAQUE@ bindings, and
-- bindings targeted by active user @RULES@ are never certified.
-- See Note [Certified logical return values].
certifyLogicalResultBinds :: [CoreRule] -> NameSet -> CoreProgram -> VarSet
certifyLogicalResultBinds extra_rules trusted_tcs binds =
    extendVarSetList certified_cafs certified_fns
  where
    pairs = flattenBinds binds

    blocks_rule BuiltinRule{} = False
    blocks_rule r = not (isAutoRule r) && not (isNeverActive (ruleActivation r))

    rule_blocked_names = mkNameSet [ru_fn r | r <- extra_rules, blocks_rule r]

    has_active_rule v =
      idName v `elemNameSet` rule_blocked_names
      || any blocks_rule (idCoreRules v)

    domain_ok ty = isRight (checkLogicalDomainType emptyFamInstEnvs trusted_tcs ty)

    eligible v =
      isNonCoVarId v
      && not (isJoinId v)
      && not (isDataConWorkId v)
      && not (isDataConWrapId v)
      && not (isWithheldBodyId v)
      && not (isOpaquePragma (idInlinePragma v))
      && not (totalityInfoAssumesPragmas (totalityInfo (idInfo v)))
      && not (has_active_rule v)

    caf_candidates =
      [ (v, rhs)
      | (v, rhs) <- pairs
      , eligible v
      , isNothing (logicalConstructorFnSig_maybe (varType v))
      , isNativeClosedIndexType (varType v)
      , domain_ok (varType v)
      ]

    fn_candidates =
      [ (v, rhs, doms, res)
      | (v, rhs) <- pairs
      , eligible v
      , Just (doms, res) <- [logicalConstructorFnSig_maybe (varType v)]
      , all domain_ok (res : doms)
      ]

    -- Certify 0-ary closed finite CAFs bottom-up (for example compiler-floated
    -- constructor trees at -O2). Do not certify calls to other named functions
    -- inside a body without propagating their rewrite-rule dependencies.
    caf_fixpoint known =
      let newly_certified =
            [ v
            | (v, rhs) <- caf_candidates
            , not (v `elemVarSet` known)
            , let is_caf w = w /= v && w `elemVarSet` known
            , isFiniteLogicalArgumentCertified is_caf (const Nothing) (const False) rhs
            ]
      in if null newly_certified
           then known
           else caf_fixpoint (extendVarSetList known newly_certified)

    certified_cafs = caf_fixpoint emptyVarSet

    certified_fns =
      [ v
      | (v, rhs, doms, res) <- fn_candidates
      , let is_caf w = w /= v && w `elemVarSet` certified_cafs
      , isFiniteLogicalFunctionBodyWith is_caf doms res rhs
      ]

-- | Check a type-level operand at its expected closed structural kind.
-- The scope predicate identifies variables introduced with logical evidence.
-- See Note [Finite constructor arguments] and Note [Certified logical return values].
isFiniteLogicalIndex :: (Var -> Bool) -> Type -> Type -> Bool
isFiniteLogicalIndex in_scope domain index =
    isNativeClosedIndexType domain && check domain index
  where
    check expected arg | Just expanded <- coreView arg = check expected expanded
    check expected (TyVarTy v) = isTyVar v && variable expected v
    check expected (TermVarTy v) = isLocalId v && variable expected v
    check expected (TyConApp tc args)
      | Just con <- isPromotedDataCon_maybe tc
      , Just (parent, actuals) <- splitTyConApp_maybe expected
      , dataConTyCon con == parent
      , let univs = dataConUnivTyVars con
            (parameters, fields) = splitAtList univs args
      , equalLength univs actuals, eqTypes parameters actuals
      = checkFields (if null univs then dataConOrigArgTys con
                                   else dataConInstOrigArgTys con actuals) fields
      | isLogicalResultTyCon tc
      , tyConArity tc == length args
      , let arg_kinds = map tyVarKind (tyConTyVars tc)
      , equalLength arg_kinds args
      , tyConResKind tc `eqType` expected
      , all isNativeClosedIndexType arg_kinds
      = and (zipWith check arg_kinds args)
    check _ _ = False

    variable expected v = in_scope v && varType v `eqType` expected

    checkFields [] [] = True
    checkFields (ty : tys) (field : fields) =
      check (scaledThing ty) field && checkFields tys fields
    checkFields _ _ = False

{- Note [Finite constructor arguments]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
To admit a closed logical natural number, check each field of the
constructor tree. Seeing the outer successor is sufficient for a Haskell
case to select an alternative, but its tail can still be a suspended
computation. A type-correct tree built solely out of saturated constructor
workers of the closed structural domain supplies a finite value.
An open tree can also use a variable whose enclosing lambda binds a
logical argument, or whose value the caller has certified. Consult the
binding occurrence in the lexical context.
This judgment also applies when a function ignores its argument.

For a nonrecursive let inside the argument, check the RHS in the outer
scope and use the result only if the body refers to the binder. This
preserves sharing and replaces any outer fact for a shadowed name.
Look through non-counting ticks and syntactically reflexive casts. This
does not remove ticks or coercions from Core. Do not look through
representation changes. The desugarer can wrap a strict source binding
as `letrec v = rhs in v` even when the RHS has no recursive occurrence.
For that shape, check the RHS with the recursive binder unavailable. An
occurrence of the binder cannot establish finiteness of its own value.

For a fully applied value lambda, check every argument in the outer scope.
Then check the body with its binders in scope. No binder supplies a premise
for any argument. This rule does not inspect an unfolding or give a logical
judgment to a function variable.

An exhaustive case on a closed structural type preserves
finiteness if the scrutinee and each branch have finite values. The finite
scrutinee supplies a premise for the case binder and for the fields of its
matched constructor. Match these field binders against the constructor's
representation types. Keep their premises in that branch only. The
alternatives must cover all constructors or start with a default. The
constructor alternatives must be distinct and in tag order. Compare
the scrutinee and branch types with the case binder and result types.
An empty case supplies no value. This check introduces no strictness in Core.

The match compiler can put a default branch in a local continuation.
See 'GHC.HsToCore.Utils.mkFailurePair'. Check its one-shot unboxed unit
lambda in its defining scope with the token unavailable. Its sole
argument must be the wired unit constructor. This also distinguishes
the checked default from a failure continuation that calls patError.
An unused failure continuation needs no finiteness proof.

At the type level, the input must have a promoted constructor at each
node or a logical variable from the context. Compare each constructor
with the declared field kind. This rules out ill-kinded subtrees when
reading an interface. Expand type synonyms so that a finite value can
have a name. The check never reduces a type family or reads a source
termination annotation.

A worker at an ordinary closed instantiation takes one type argument per
universal parameter, then all its representation fields. Check the
instantiated result type and compare the payload types with the instantiated
representation fields. The closed domain check excludes representation-changing
wrappers, function fields and existential constructors. In case alternatives,
instantiate the field types with the same arguments as the scrutinee.
Type-level operands still use monomorphic constructors. This rule does
not evaluate a Haskell expression or change its strictness.

The type constructor caches the closed domain check for nullary types.
For other types, check the exact result type each time. Check the constructor
worker, arity, fields, and lexical scope at every occurrence.
-}

{- Note [Published logical constructor functions]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A logical function signature promises a finite argument, not a finite result.
To accept a saturated call to an imported function in an ordinary logical
argument, inspect its published Core body from its interface.

Require a monomorphic chain of unrestricted unmatchable value arrows over
closed structural domains and a closed structural result. Reject withheld and
OPAQUE definitions. Check every actual argument in the caller's outer scope.

Check the imported body in an empty outer scope with no function-body lookup.
This prevents binder capture from the caller and rejects recursion and calls
to other named functions. Peel explicit value lambdas against the declared
domains, look through compiler-generated multiplicity-weakening casts on
eta-reduced constructors, and apply fresh local placeholders for any
eta-reduced trailing parameters. Then check the resulting body and its type
with 'isFiniteLogicalArgumentIn'. This checks every constructor, field, let
binding, and case branch in the body.

When the provider optimizer floats a closed structural subexpression into a
top-level CAF, record the checked CAF body alongside the function body. If
inlining reduces a verified call to that CAF, Core Lint verifies the CAF body
directly in an empty outer scope.

The type checker records the body dependency for recompilation and rejects
active local or imported rewrite rules on the called function and its floated
CAFs. In 'RetainedCore' mode, CSE and worker/wrapper preserve the standalone
body of a nonrecursive published logical constructor function so optimization
does not replace its published body with an alias or an unboxed worker call.
Core Lint rechecks the same bodies independently across every Core pass
without changing the runtime call or its lazy demand.
-}

{- Note [Logical sorts and universe stratification]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Outside @-XLogicalTypes@, ordinary Haskell (%P) and @-XDependentTypes@ keep
@Type :: Type@ unchanged with no universe levels and no syntax changes.

Inside the logical fragment (%L) under @-XLogicalTypes@, type safety,
erasure, and termination alone do not establish logical consistency (that
@Void@ is uninhabited). Three static gates close the known paradoxes:

1. Strict positivity and guarded newtypes: every datatype and class used in %L
   must pass the shared SCC/family/GADT strict positivity check
   ('isStrictlyPositiveDatatypeWith' with 'isLogicalAlgOrClassTyCon', see
   Note [Positivity through type families and indices]), including constructor
   fields, GADT equality specs, constraints ('theta'), universal and
   existential variable kinds (including existential 'CoVar's), and guarded
   recursive newtypes.
2. Unconditional totality and no TRUSTED assumptions: %L rejects any datatype
   marked @TRUSTED@ (either locally in @tcg_trusted_tcs@ or imported with
   @isAssumedTrustedTyCon@) and any binding whose totality relies on a
   @TERMINATING@ or @TRUSTED@ pragma or a non-core plugin verdict.
3. Variant A inferred predicative universe stratification: small strictly
   positive predicative datatypes (such as @Bool@, @Nat@, @Maybe@, @Tree@,
   and @Vec@) live at level L0. Rank-1 polymorphic signatures and
   type-classifying kinds over L0 (such as @forall (a :: Type). a -> a@ and
   @Nat -> Type@) live at L1. The checker rejects @Type :: Type@ self-typing,
   impredicative datatype constructors (existential or higher-rank
   @forall (a :: Type)@ in fields, GADT equalities, constraints, or binder
   kinds), impredicative instantiation of L0 parameters with L1+ types
   (closing Hurkens' paradox), unexpanded open/opaque type families, abstract
   datatypes, and fuel exhaustion.

Declarations imported from ordinary (non-@-XLogicalTypes@) modules are
level-checked and positivity-checked on demand when they cross into %L, so
@base@ and @dependent-base@ remain usable without edits while failing closed
on non-positive, @TRUSTED@, open-family, or impredicative declarations.
-}

{- Note [Certified logical return values]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A signature such as @copy :: Bool %L -> Maybe Bool@ constrains its input, not
its result: a function of that same type may still return @Just undefined@.
To accept @copy b@ in a %L argument or an erased @@(copy b) position across a
separately compiled, source-hidden interface, the producer certifies the body
in 'certifyLogicalResultBinds' during 'GHC.Iface.Tidy.tidyProgram'.

Certification runs a monotone bottom-up fixpoint over the module's tidied
bindings, verifying every constructor, lazy field, nonrecursive let, and
exhaustive case branch under the %L premises while rejecting recursion,
partial branches, @TERMINATING@/@TRUSTED@ assumptions, @OPAQUE@ or withheld
definitions, and active user @RULES@.

The certified verdict is stored in 'logicalResultInfo' on 'IdInfo' (serialized
as 'ifIdLogicalResult' on 'IfaceId') and mirrored to 'famTcLogicalResult' on
the binding's source-table 'FamilyTyCon' (serialized as 'ifFamLogicalResult'
on 'IfaceFamily'). Both booleans select distinct 'Binary' tags in
'GHC.Iface.Syntax' so changing a body from @Just b@ to @Just undefined@
changes the interface ABI fingerprint and forces client recompilation even
when the declared type is unchanged.
-}

-- | Is @tc@ a concrete algebraic datatype (data or newtype) subject to
-- strict positivity checking?
isAlgDataTyCon :: TyCon -> Bool
isAlgDataTyCon tc =
  isAlgTyCon tc && not (isClassTyCon tc)
    && not (isAbstractTyCon tc) && not (isFamilyTyCon tc)

-- | Like 'isAlgDataTyCon', and also includes concrete class dictionary
-- 'TyCon's so logical strict positivity catches mutual recursion and
-- contravariant wrappers routed through typeclass constraints.
isLogicalAlgOrClassTyCon :: TyCon -> Bool
isLogicalAlgOrClassTyCon tc =
  isAlgTyCon tc && not (isAbstractTyCon tc) && not (isFamilyTyCon tc)

-- | Compute the mutually recursive algebraic datatype SCCs reachable within
-- the same unit from a seed list of 'TyCon's (covering both local and
-- same-unit imported datatypes, including @hs-boot@ cycles).
computeDatatypeSccs :: FamReachCache -> FamInstEnvs -> [TyCon] -> NameEnv ([TyCon], NameSet)
computeDatatypeSccs = computeDatatypeSccsWith isAlgDataTyCon

-- | Parameterized variant of 'computeDatatypeSccs' selecting which 'TyCon's
-- participate as SCC nodes (for example 'isAlgDataTyCon' or
-- 'isLogicalAlgOrClassTyCon').
computeDatatypeSccsWith :: (TyCon -> Bool) -> FamReachCache -> FamInstEnvs -> [TyCon]
                        -> NameEnv ([TyCon], NameSet)
computeDatatypeSccsWith is_node fam_cache fam_envs seeds = mkNameEnv
  [ (tyConName t, (ts, names))
  | scc <- stronglyConnCompFromEdgedVerticesUniq
             [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- refined_reached ]
  , let ts    = flattenSCC scc
        names = mkNameSet (map tyConName ts)
  , t <- ts
  ]
  where
    reached = go emptyNameSet (filter is_node seeds)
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
      , is_node t'
      , sameUnit t t'
      ]

    fieldNeedsRefine scc_set t ty =
      let ty' = expandTypeSynonyms ty
      in any (\t' -> is_node t' && t' /= t && tyConName t' `elemNameSet` scc_set)
             (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))

    refineNext scc_set t =
      [ t'
      | t' <- nonDetEltsUniqSet $ unionManyUniqSets
                [ let ty' = expandTypeSynonyms ty
                      raw = nonDetEltsUniqSet (tyConsOfType ty')
                      fast = reachableFromTyConsSetWith fam_cache raw
                      needs_norm =
                        any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                          || any (\u -> is_node u && u /= t && tyConName u `elemNameSet` scc_set)
                                 (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))
                  in if needs_norm
                       then mkUniqSet (reachableTyConsWith fam_cache fam_envs ty')
                       else fast
                | ty <- conTys t
                ]
      , is_node t'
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

{- Note [Positivity through type families and indices]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The positivity check looks for the recursive TyCons in the field types of a
constructor. A syntactic search is not enough:

  * A type family can hide the occurrence. In
      type family Self where Self = T
      data T = MkT (Self -> Void)
    the field never names T, but it is `T -> Void`. So the check first
    normalises a field type with the visible family instances
    ('normaliseField'). Then it follows every closed type family
    application that is left: it takes the TyCons on the right-hand sides of
    all equations of the family ('reachableTyCons'). A source table of a
    large elimination, such as `dP u` on a retained field, is such a family.

  * The check cannot see the types that an application of an open family,
    an abstract closed family (@CTF_Abstract@ from an @hs-boot@ file), a
    withheld source table (@T:f@), a pair placeholder (@P1:@ / @P2:@), or an
    unverified uninterpreted family (@U:f@) stands for. Such an application
    counts as an occurrence of every TyCon ('isOpaqueFamilyWith'). An
    ordinary closed type family with zero equations (@type family Emp x
    where {}@) or a non-withheld uninterpreted family (@U:f@) cannot gain
    new equations elsewhere, so it is not opaque; any recursive TyCon or
    risky variable in its arguments is still rejected.
    See Note [Equationless closed and uninterpreted families in positivity].

  * Promoted data constructors (such as @y ': ys@ or @'(x, y)@) are
    generative and carry no negative arrows of their own, so in strictly
    positive positions the check recurses structurally over their arguments
    ('isPromotedDataCon'). Negative positions still require 'no_risk'.
    By contrast, index-only arguments of @(:~:)@ and kind-based shortcuts
    for phantom-parameter datatypes must stay checked: an equality witness
    @(x :~: c (c ()))@ or @(b :~: c (c ()))@ with higher-kinded existential
    @c :: Type -> Type@ encodes non-termination with zero recursion.

  * A GADT index can relate an existential type variable to the datatype
    itself. In
      data R a where
        MkR :: (c (c Unit) -> Void) -> R (c Unit)
    no field names R, but a match on `x :: R (R Unit)` gives `c ~ R` by the
    injectivity of type application, so the field is `R (R Unit) -> Void`
    and `w x = case x of MkR f -> f x` applies its own argument. Agda rejects
    such a constructor with a universe check, because it quantifies over
    `Set -> Set`; Haskell has `Type :: Type`, so this check rejects it
    instead. Other evidence can determine an existential variable too: a
    constraint (an equality, a superclass equality, or `Typeable` with
    `eqT`), and also a field, such as `b :~: S` or `TypeRep b` in
      data S = forall b. MkS (b :~: S) (b -> N)
    where `w s@(MkS Refl f) = f s` applies its own argument. So a test of
    the constraints is not enough. Every existential variable whose kind
    can hold the type of a value ('kindHoldsTypes') counts as a variable
    that carries the recursive TyCons in a position that is not strictly
    positive: to the left of an
    arrow, also inside another TyCon such as `Ap c` for
    `newtype Ap c = Ap (c (c Unit))`, whose field uses its parameter. In a
    strictly positive position, such as the field `p x` of
    `AllCons :: p x -> All p xs -> All p (x : xs)`, the variable is
    harmless. A universally quantified parameter is not affected: the type
    of the scrutinee fixes it, so it cannot make the type of a field equal
    to the type of the scrutinee. The containers check its uses. A
    variable of a data kind can hold a type too: with
    `data Box = B (Type -> Type)`, an existential `b :: Box` can be `B R`.

  * The universal variables of each constructor of a container TyCon are
    replaced by the TyCon's own type variables in its fields, so that the
    check sees the parameters that the container's arguments carry, also for
    an imported container. The constructor's existential variables stay.

  * A higher-order container such as @FieldStep lit red ord es es'@ can take
    a partially applied recursive TyCon (such as @RStep@ or
    @PrimFieldReduction sig@) as a parameter. The supplied prefix arguments
    must satisfy the recursive occurrence rules, and the container parameter
    becomes an active recursive variable. Inside the container's constructors,
    any application headed by an active recursive variable requires all
    arguments to carry no recursive or risky variables.

  * Container arguments that carry only a bare first-order risky existential
    variable (not tied to a recursive TyCon, constraint, or higher-kinded
    existential) stay in the risky set inside the container instead of being
    promoted to recursive variables. That keeps negative positions and
    compound arguments rejected while allowing strictly positive indexed
    fields such as @red x x'@ in non-recursive polymorphic GADTs.

The normalisation uses a fuel bound, so that a looping family cannot make
the check loop.
-}

{- Note [Equationless closed and uninterpreted families in positivity]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A closed type family with no equations ('CTF Nothing') arises in four ways:

  1. A user declaration @type family Emp x where {}@. No other module can
     add equations to a closed family. An @hs-boot@ abstract closed family
     uses 'CTF_Abstract' instead.
  2. A withheld source table @T:f@ whose equations were omitted because the
     owner body was withheld. Another module or runtime context can equate it
     to an arbitrary type, so it must stay opaque.
  3. Private pair-field placeholders @P1:f@ and @P2:f@, which stand for
     unevaluated pair components and must stay opaque.
  4. An uninterpreted term family @U:f@ created for a function without
     checked equations (such as @absurd :: Void -> a@ or a function over an
     indexed argument). As long as @U:f@ is not from an @hs-boot@ import and
     its owner @f@ is not withheld ('isWithheldBodyId'), no equations can be
     added to @U:f@ outside its defining module. Local @TyCon@s are also
     refreshed through 'tcg_type_env' ('pfe_resolve') so equations published
     after datatype declarations are always visible.

Because any recursive 'TyCon' or risky variable inside an argument of an
equationless family is already caught by 'tyConsOfType', 'tyCoVarsOfType',
and the unreduced-family rejection in 'strictlyPositiveInSetWith', treating
cases (1) and non-withheld (4) as non-opaque preserves strict positivity
while accepting empty closed families and uninterpreted calls such as
@absurd v@.
-}

-- | Module-local family resolution and opacity policy for positivity checking.
-- See Note [Equationless closed and uninterpreted families in positivity].
data PosFamEnv = PosFamEnv
  { pfe_resolve       :: TyCon -> TyCon
  , pfe_is_source_imp :: Name -> Bool
  , pfe_safe_uninterp :: !NameSet
  }

-- | Conservative pure 'PosFamEnv' that treats all withheld @T:@ tables,
-- @P1:/P2:@ placeholders, and uninterpreted @U:@ families as opaque.
defaultLogicalPosFamEnv :: PosFamEnv
defaultLogicalPosFamEnv = PosFamEnv
  { pfe_resolve       = id
  , pfe_is_source_imp = const False
  , pfe_safe_uninterp = emptyNameSet
  }

-- | Memoised map from a closed type family 'TyCon' to the deduplicated set of
-- 'TyCon's reachable through its equations.
type FamReachCache = TyCon -> UniqSet TyCon

-- | Build a per-module closed-family reachability cache covering all closed
-- families reachable from @seeds@ and from the constructor signatures of
-- same-unit algebraic datatypes reachable from @seeds@. Each closed-family
-- equation RHS is expanded and scanned at most once.
mkFamReachCache :: PosFamEnv -> FamInstEnvs -> [TyCon] -> FamReachCache
mkFamReachCache = mkFamReachCacheWith isAlgDataTyCon

-- | Parameterized variant of 'mkFamReachCache' selecting which 'TyCon's are
-- traversed for closed-family seeds.
mkFamReachCacheWith :: (TyCon -> Bool) -> PosFamEnv -> FamInstEnvs -> [TyCon] -> FamReachCache
mkFamReachCacheWith is_node pos_env fam_envs seeds = \tc0 ->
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
      | is_node tc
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
                            || (is_node t''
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
-- See Note [Positivity through type families and indices].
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
-- See Note [Positivity through type families and indices].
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
-- See Note [Equationless closed and uninterpreted families in positivity].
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
  | pfe_is_source_imp pos_env nm    = True
  | isJust (sourceTableTermOcc occ) = True
  | isSourcePairOcc occ             = True
  | isJust (uninterpretedTermOcc occ) =
      not (nm `elemNameSet` pfe_safe_uninterp pos_env)
  | otherwise                       = False
  where
    nm  = tyConName tc
    occ = getOccName nm
    isSourcePairOcc o =
      isTcOcc o && ("P1:" `isPrefixOf` occNameString o || "P2:" `isPrefixOf` occNameString o)

-- | Can a type of this kind be, or contain, the type of a value? A kind can
-- when it mentions @TYPE@, @CONSTRAINT@, a type family, a class, an abstract
-- datatype, a variable of such a kind, or a datatype whose instantiated
-- constructor fields or existential kinds hold types, as @data Box = B
-- (Type -> Type)@ or @[Type]@ has. So @Natural@, @[Natural]@, @Bool -> Bool@
-- and @UTerm n@ with @n :: Nat@ cannot.
-- See Note [Positivity through type families and indices].
kindHoldsTypes :: Kind -> Bool
kindHoldsTypes = fst . kindHoldsTypesState emptyNameSet

-- | Variant of 'kindHoldsTypes' that threads a set of nullary algebraic
-- 'TyCon's already proven not to hold types across repeated checks.
kindHoldsTypesState :: NameSet -> Kind -> (Bool, NameSet)
kindHoldsTypesState known_safe k0 = case go emptyNameSet known_safe k0 of
  (True, _)      -> (True, known_safe)
  res@(False, _) -> res
  where
    -- @seen@ tracks parameterised algebraic TyCons on the current path;
    -- @no_types@ tracks nullary algebraic TyCons already proven not to hold
    -- types within this traversal, avoiding exponential re-walks of mutually
    -- recursive first-order syntax datatypes.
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
isStrictlyPositiveDatatype = isStrictlyPositiveDatatypeWith isAlgDataTyCon

-- | Parameterized variant of 'isStrictlyPositiveDatatype' selecting which
-- 'TyCon's are expanded as containers and SCC members.
isStrictlyPositiveDatatypeWith :: (TyCon -> Bool) -> PosFamEnv -> FamReachCache -> FamInstEnvs
                               -> NameEnv Bool -> NameSet -> TyCon -> Bool
isStrictlyPositiveDatatypeWith is_node pos_env fam_cache fam_envs scc_eq_specs_clean scc_names tc =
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
          -- An existential variable that appears alongside a recursive TyCon
          -- inside a non-recursive container field (such as @b :~: S@), in a
          -- constructor constraint @theta@ (such as @Typeable xs@ or an
          -- equality), or alongside a higher-kinded risky variable in a field
          -- can be equated to a recursive or higher-kinded type, so treat it
          -- as carrying a recursive occurrence across all fields.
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
                 && all (strictlyPositiveInSetWith is_node pos_env fam_cache fam_envs scc_eq_specs_clean safe1 scc_names eq_risky risky . scaledThing)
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
-- @tc@ never occurs in a non-strictly-positive position (to the left of an
-- arrow, in a binder kind, in a constraint @theta@, or in a non-positive
-- container) in any constructor of @tc@.
paramPositiveInTyConWith :: (TyCon -> Bool) -> FamInstEnvs -> NameSet -> TyCon -> Var -> Bool
paramPositiveInTyConWith is_node fam_envs rec_tcs tc param_tv =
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
            | tyConName tc' `elemNameSet` rec_tcs || tyConName tc' `elemNameSet` seen
            -> all (pos_in seen active) args
            | is_node tc'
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
-- See Note [Positivity through type families and indices].
strictlyPositiveInSetWith :: (TyCon -> Bool) -> PosFamEnv -> FamReachCache -> FamInstEnvs
                          -> NameEnv Bool -> NameSet -> NameSet -> VarSet -> VarSet -> Type -> Bool
strictlyPositiveInSetWith is_node pos_env fam_cache fam_envs scc_eq_specs_clean safe_kinds
                          initial_rec_tcs initial_pos_tvs initial_risky_tvs ty_in =
  go True initial_rec_tcs initial_pos_tvs initial_risky_tvs ty_in
  where
    kindHolds k = fst (kindHoldsTypesState safe_kinds k)
    hasFamily ty =
      any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType (expandTypeSynonyms ty)))

    -- No occurrence: no variable that carries a recursive TyCon, and no
    -- recursive TyCon (also behind a family).
    no_occ rec_tcs pos_tvs ty
      | isEmptyVarSet (tyCoVarsOfType ty `intersectVarSet` pos_tvs)
      = not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty)
      | hasFamily ty
      = let ty' = normaliseField fam_envs ty
        in isEmptyVarSet (tyCoVarsOfType ty' `intersectVarSet` pos_tvs)
             && not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty')
      | otherwise = False

    -- Nothing that can become an occurrence: also no risky variable. A
    -- position that is not strictly positive needs this.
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
            -- An application of a variable in a strictly positive position
            -- is fine when its arguments carry no recursive occurrence and no
            -- compound or higher-kinded risky variable. When the head itself
            -- carries a recursive TyCon (from a higher-order container), no
            -- argument may carry a risky variable either.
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
            | is_node tc
            , let tc_tvs = tyConTyVars tc
            , eqSpecsSafe same_rec rec_tcs pos_tvs tc
            -> if tyConName tc `elemNameSet` rec_tcs
                 then length args <= length tc_tvs &&
                      all (\(tv, arg) ->
                        no_risk rec_tcs pos_tvs risky_tvs arg
                          || whnfField fam_envs arg `eqType` mkTyVarTy tv
                          || (no_occ rec_tcs pos_tvs arg
                              && paramPositiveInTyConWith is_node fam_envs rec_tcs tc tv))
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
