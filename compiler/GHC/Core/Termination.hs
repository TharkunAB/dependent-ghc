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
  ) where

import GHC.Prelude

import GHC.Builtin.KnownKeys (cONSTRAINTTyConKey, tYPETyConKey)
import GHC.Builtin.WiredIn.Types (manyDataConTy, unboxedUnitDataCon, unboxedUnitTy, unmatchableDataConTy)
import GHC.Core (Alt(..), AltCon(..), Bind(..), CoreExpr, CoreProgram, CoreRule(..),
                 Expr(..), collectArgsTicks, collectBinders, flattenBinds, isAutoRule,
                 isTypeArg, ltAlt, mkApps, ruleActivation)
import GHC.Core.Coercion (isReflCo)
import GHC.Core.DataCon (dataConExTyCoVars, dataConInstArgTys, dataConInstOrigArgTys,
                         dataConOrigArgTys, dataConOrigResTy, dataConRepArgTys,
                         dataConTyCon, dataConUnivTyVars, dataConWorkId)
import GHC.Core.FVs (exprFreeVars)
import GHC.Core.TyCo.Compare (eqType, eqTypes)
import GHC.Core.TyCo.FVs (tyCoVarsOfTypes)
import GHC.Core.TyCo.Rep (Coercion(FunCo, SubCo, TransCo, UnivCo, fco_afl, fco_afr, fco_arg,
                                   fco_ma, fco_mult, fco_res),
                          Type(..), UnivCoDeps(NoUnivCoDeps),
                          UnivCoProvenance(SubMultProv), scaledThing)
import GHC.Core.TyCon (TyCon, isAlgTyCon, isAssumedTrustedTyCon, isClassTyCon,
                       isLogicalResultTyCon, isNewTyCon, isPromotedDataCon_maybe, isTcTyCon,
                       isTypeFamilyTyCon, newTyConRhs, tyConArity, tyConDataCons, tyConName,
                       tyConResKind, tyConTyVars)
import GHC.Core.Type (coreFullView, coreView, isManyTy, isNativeClosedIndexType, isOneTy,
                      mkVisFunTyManyU, splitFunTy_maybe, splitTyConApp_maybe, substTyWith)
import GHC.Core.Utils (applyTypeToArgs_maybe, exprType)
import GHC.Data.FastString (fsLit)
import GHC.Types.Basic (isOneShotInfo)
import GHC.Types.Id (Id, idCoreRules, idInfo, idInlinePragma, idMult, idName, idOneShotInfo,
                     isDataConWorkId, isDataConWorkId_maybe, isDataConWrapId, isExportedId,
                     isGlobalId, isJoinId, isWithheldBodyId, mkSysLocal)
import GHC.Types.Id.Info (logicalResultInfo, totalityInfo)
import GHC.Types.InlinePragma (isNeverActive, isOpaquePragma)
import GHC.Types.Name (Name)
import GHC.Types.Name.Set (NameSet, elemNameSet, emptyNameSet, extendNameSet, mkNameSet, unitNameSet)
import GHC.Types.Tickish (tickishCounts)
import GHC.Types.Totality (TotalityInfo(..), TotalityProvenance(..), TotalityVerdict(..),
                           isEmptyTotalityAssumptions, isPluginTotalityProv)
import GHC.Types.Unique (hasKey, mkUniqueGrimilyWithTag)
import GHC.Types.Var (Var, VarBndr(..), isCoVar, isFUNArg, isLocalId, isNonCoVarId,
                      isTyVar, tyVarKind, varType)
import GHC.Types.Var.Env (VarEnv, emptyVarEnv, extendInScopeSet, extendVarEnv,
                          extendVarEnvList, lookupVarEnv, mkInScopeSet, uniqAway)
import GHC.Types.Var.Set (VarSet, elemVarSet, emptyVarSet, extendVarSetList, mkVarSet, unionVarSet)
import GHC.Utils.Misc (equalLength, splitAtList)

import Control.Monad (foldM)
import Data.Either (isRight)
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
checkLogicalDomainType :: (TyCon -> [Type] -> Maybe Type)
                       -> NameSet
                       -> Type
                       -> Either LogicalSoundnessFailure ()
checkLogicalDomainType expand_fam trusted_tcs ty = do
  lvl <- checkLogicalTypeWith expand_fam trusted_tcs ty
  if lvl <= logicalLevel0
    then Right ()
    else Left (LogicalUniverseViolation ty)

-- | Check that a type is predicatively stratified (at most L1 for signatures
-- and kinds, with no Type :: Type self-typing, impredicative constructors,
-- non-positive datatypes, or TRUSTED datatypes).
-- See Note [Logical sorts and universe stratification].
checkLogicalTypePredicative :: (TyCon -> [Type] -> Maybe Type)
                            -> NameSet
                            -> Type
                            -> Either LogicalSoundnessFailure LogicalLevel
checkLogicalTypePredicative = checkLogicalTypeWith

-- | Infer the predicative universe level of a type in %L while checking
-- strict positivity, guarded newtypes, absence of TRUSTED datatypes, and
-- predicative constructor and application stratification on demand.
-- See Note [Logical sorts and universe stratification].
checkLogicalTypeWith :: (TyCon -> [Type] -> Maybe Type)
                     -> NameSet
                     -> Type
                     -> Either LogicalSoundnessFailure LogicalLevel
checkLogicalTypeWith expand_fam trusted_tcs root_ty =
    infer emptyNameSet 32 root_ty
  where
    is_trusted_tc tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` trusted_tcs

    is_type_sort ty = case coreFullView ty of
      TyConApp tc _ -> tc `hasKey` tYPETyConKey || tc `hasKey` cONSTRAINTTyConKey
      _             -> False

    view_type fuel ty0 = case coreFullView ty0 of
      ty@(TyConApp tc args)
        | fuel > 0
        , isTypeFamilyTyCon tc
        , Just ty' <- expand_fam tc args
        -> view_type (fuel - 1) ty'
        | otherwise -> ty
      ty -> ty

    -- Mark which TyCon parameters are kind parameters (mentioned in the kind
    -- of a later parameter of the same TyCon, e.g. @k@ in @Proxy :: forall k. k -> Type@).
    kind_param_flags :: [Var] -> [Bool]
    kind_param_flags [] = []
    kind_param_flags (tv : rest) =
      let later_fvs = tyCoVarsOfTypes (map tyVarKind rest)
      in (tv `elemVarSet` later_fvs) : kind_param_flags rest

    infer :: NameSet -> Int -> Type -> Either LogicalSoundnessFailure LogicalLevel
    infer checked fuel ty0 = case view_type fuel ty0 of
      ty | is_type_sort ty -> Right logicalLevel1
      TyVarTy tv -> do
        lk <- infer checked fuel (tyVarKind tv)
        Right (LogicalLevel (max 0 (unLogicalLevel lk - 1)))
      TermVarTy v -> do
        lk <- infer checked fuel (varType v)
        Right (LogicalLevel (max 0 (unLogicalLevel lk - 1)))
      ty@(TermAppTy f arg) -> do
        if totalityInfoAssumesPragmas (totalityInfo (idInfo f))
          then Left (LogicalAssumedTotalBinding (idName f))
          else do
            lf <- infer checked fuel (varType f)
            la <- infer checked fuel arg
            if la > logicalLevel0
              then Left (LogicalUniverseViolation ty)
              else Right (max (LogicalLevel (max 0 (unLogicalLevel lf - 1))) la)
      ty@(ClassAppTy _ insts dict operand _kind) -> do
        mapM_ (\a -> do
                 la <- infer checked fuel a
                 if la <= logicalLevel1
                   then Right ()
                   else Left (LogicalUniverseViolation ty))
              insts
        ld <- infer checked fuel dict
        lo <- infer checked fuel operand
        if ld > logicalLevel0 || lo > logicalLevel0
          then Left (LogicalUniverseViolation ty)
          else Right logicalLevel0
      LitTy _ -> Right logicalLevel0
      CoercionTy _ -> Right logicalLevel0
      CastTy t _ -> infer checked fuel t
      ty@(AppTy f a) -> do
        lf <- infer checked fuel f
        la <- infer checked fuel a
        if la > logicalLevel0
          then Left (LogicalUniverseViolation ty)
          else Right (max lf la)
      FunTy _ _ _ arg res -> do
        la <- infer checked fuel arg
        lr <- infer checked fuel res
        Right (max la lr)
      DepFunTy _ b res -> do
        lb <- infer checked fuel (varType b)
        lr <- infer checked fuel res
        Right (max lb lr)
      DepDictTy b res -> do
        lb <- infer checked fuel (varType b)
        lr <- infer checked fuel res
        Right (max lb lr)
      ForAllTy _ (Bndr tv _) body -> do
        lk <- infer checked fuel (tyVarKind tv)
        lb <- infer checked fuel body
        Right (max lk lb)
      ExistsTy _ tv body -> do
        lk <- infer checked fuel (tyVarKind tv)
        lb <- infer checked fuel body
        Right (max lk lb)
      ty@(TyConApp tc args)
        | Just dc <- isPromotedDataCon_maybe tc -> do
            let parent = dataConTyCon dc
            checked' <- check_alg_tycon checked fuel parent
            check_tycon_args checked' fuel ty (tyConTyVars tc) args
            Right logicalLevel0
        | isAlgTyCon tc, not (isClassTyCon tc), not (isTcTyCon tc) -> do
            checked' <- check_alg_tycon checked fuel tc
            check_tycon_args checked' fuel ty (tyConTyVars tc) args
            Right logicalLevel0
        | otherwise -> do
            check_tycon_args checked fuel ty (tyConTyVars tc) args
            Right logicalLevel0

    check_tycon_args checked fuel whole_ty tvs args = go (kind_param_flags tvs) args
      where
        go _ [] = Right ()
        go flags (arg : rest) = do
          let is_kind_param = case flags of { f : _ -> f; [] -> False }
              rest_flags    = case flags of { _ : fs -> fs; [] -> [] }
          la <- infer checked fuel arg
          if is_kind_param
            then if la <= logicalLevel1
                   then go rest_flags rest
                   else Left (LogicalUniverseViolation whole_ty)
            else if la <= logicalLevel0
                   then go rest_flags rest
                   else Left (LogicalUniverseViolation whole_ty)

    check_alg_tycon :: NameSet -> Int -> TyCon -> Either LogicalSoundnessFailure NameSet
    check_alg_tycon checked fuel tc
      | is_trusted_tc tc = Left (LogicalTrustedDatatype (tyConName tc))
      | tyConName tc `elemNameSet` checked = Right checked
      | otherwise = do
          when_newtype_guarded (unitNameSet (tyConName tc)) fuel tc
          check_positivity_root fuel tc
          let checked' = extendNameSet checked (tyConName tc)
          mapM_ (check_datacon_predicative checked' fuel) (tyConDataCons tc)
          Right checked'

    -- Reject unguarded recursive newtypes (for example @newtype Loop = Loop Loop@).
    when_newtype_guarded :: NameSet -> Int -> TyCon -> Either LogicalSoundnessFailure ()
    when_newtype_guarded seen fuel tc
      | not (isNewTyCon tc) = Right ()
      | otherwise =
          let (_, rhs) = newTyConRhs tc
          in case view_type fuel rhs of
               TyConApp tc' _
                 | tyConName tc' `elemNameSet` seen ->
                     Left (LogicalNonPositiveDatatype (tyConName tc))
                 | isNewTyCon tc', not (isTcTyCon tc') ->
                     when_newtype_guarded (extendNameSet seen (tyConName tc')) fuel tc'
               _ -> Right ()

    -- Check strict positivity of @root_tc@ on demand (including mutual
    -- recursion and contravariant wrappers).
    check_positivity_root :: Int -> TyCon -> Either LogicalSoundnessFailure ()
    check_positivity_root fuel root_tc = do
      let root_name = tyConName root_tc
          ancestors = unitNameSet root_name
          pos_seen0 = unitNameSet root_name
      if isNewTyCon root_tc
        then let (_, rhs) = newTyConRhs root_tc
             in () <$ check_pos root_name ancestors pos_seen0 emptyNameSet False fuel rhs
        else () <$ foldM (\seen dc ->
                            foldM (\s sfty ->
                                     check_pos root_name ancestors s emptyNameSet False fuel (scaledThing sfty))
                                  seen (dataConOrigArgTys dc))
                         pos_seen0 (tyConDataCons root_tc)

    check_pos :: Name -> NameSet -> NameSet -> NameSet -> Bool -> Int -> Type
              -> Either LogicalSoundnessFailure NameSet
    check_pos root_name ancestors pos_seen neg_seen in_neg fuel ty0 = case view_type fuel ty0 of
      TyVarTy _ -> Right pos_seen
      TermVarTy _ -> Right pos_seen
      LitTy _ -> Right pos_seen
      CoercionTy _ -> Right pos_seen
      CastTy t _ -> check_pos root_name ancestors pos_seen neg_seen in_neg fuel t
      TermAppTy _ arg ->
        if not in_neg && mentions_ancestors ancestors fuel arg
          then Left (LogicalNonPositiveDatatype root_name)
          else check_pos root_name ancestors pos_seen neg_seen in_neg fuel arg
      ClassAppTy _ insts dict operand _ ->
        foldM (\s t -> check_pos root_name ancestors s neg_seen in_neg fuel t)
              pos_seen (insts ++ [dict, operand])
      AppTy f a -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen in_neg fuel f
        if not in_neg && mentions_ancestors ancestors fuel a
          then Left (LogicalNonPositiveDatatype root_name)
          else check_pos root_name ancestors s1 neg_seen in_neg fuel a
      FunTy _ _ _ arg res -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen True fuel arg
        check_pos root_name ancestors s1 neg_seen in_neg fuel res
      DepFunTy _ b res -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen True fuel (varType b)
        check_pos root_name ancestors s1 neg_seen in_neg fuel res
      DepDictTy b res -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen True fuel (varType b)
        check_pos root_name ancestors s1 neg_seen in_neg fuel res
      ForAllTy _ (Bndr tv _) body -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen True fuel (tyVarKind tv)
        check_pos root_name ancestors s1 neg_seen in_neg fuel body
      ExistsTy _ tv body -> do
        s1 <- check_pos root_name ancestors pos_seen neg_seen True fuel (tyVarKind tv)
        check_pos root_name ancestors s1 neg_seen in_neg fuel body
      TyConApp tc args
        | is_trusted_tc tc -> Left (LogicalTrustedDatatype (tyConName tc))
        | in_neg -> do
            if tyConName tc `elemNameSet` ancestors
              then Left (LogicalNonPositiveDatatype (tyConName tc))
              else do
                s1 <- foldM (\s a -> check_pos root_name ancestors s neg_seen True fuel a) pos_seen args
                if isAlgTyCon tc && not (isClassTyCon tc) && not (isTcTyCon tc)
                   && not (tyConName tc `elemNameSet` neg_seen)
                  then let neg_seen' = extendNameSet neg_seen (tyConName tc)
                       in if isNewTyCon tc
                            then check_pos root_name ancestors s1 neg_seen' True fuel (snd (newTyConRhs tc))
                            else foldM (\s dc ->
                                          foldM (\s' sfty ->
                                                   check_pos root_name ancestors s' neg_seen' True fuel (scaledThing sfty))
                                                s (dataConOrigArgTys dc))
                                       s1 (tyConDataCons tc)
                  else Right s1
        | tyConName tc `elemNameSet` ancestors ->
            -- Positive recursive occurrence: check arguments and reject any
            -- ancestor passed into a contravariant parameter of tc.
            foldM (\s (tv, arg) -> do
                     if mentions_ancestors ancestors fuel arg && tyvar_occurs_negatively fuel tc tv
                       then Left (LogicalNonPositiveDatatype (tyConName tc))
                       else Right ()
                     check_pos root_name ancestors s neg_seen False fuel arg)
                  pos_seen (zip (tyConTyVars tc) args)
        | isAlgTyCon tc, not (isClassTyCon tc), not (isTcTyCon tc) -> do
            let arg_has_anc = any (mentions_ancestors ancestors fuel) args
            if arg_has_anc
              then do
                let ancestors' = extendNameSet ancestors (tyConName tc)
                if isNewTyCon tc
                  then let (nt_tvs, rhs) = newTyConRhs tc
                           rhs' = if nt_tvs `equalLength` args then substTyWith nt_tvs args rhs else rhs
                       in check_pos root_name ancestors' pos_seen neg_seen False fuel rhs'
                  else foldM (\s dc ->
                                let univs = dataConUnivTyVars dc
                                    ftys  = if univs `equalLength` args
                                              then map scaledThing (dataConInstOrigArgTys dc args)
                                              else map scaledThing (dataConOrigArgTys dc)
                                in foldM (\s' fty -> check_pos root_name ancestors' s' neg_seen False fuel fty)
                                         s ftys)
                             pos_seen (tyConDataCons tc)
              else do
                s1 <- foldM (\s a -> check_pos root_name ancestors s neg_seen False fuel a) pos_seen args
                if tyConName tc `elemNameSet` s1
                  then Right s1
                  else let s2 = extendNameSet s1 (tyConName tc)
                           ancestors' = extendNameSet ancestors (tyConName tc)
                       in if isNewTyCon tc
                            then check_pos root_name ancestors' s2 neg_seen False fuel (snd (newTyConRhs tc))
                            else foldM (\s dc ->
                                          foldM (\s' sfty ->
                                                   check_pos root_name ancestors' s' neg_seen False fuel (scaledThing sfty))
                                                s (dataConOrigArgTys dc))
                                       s2 (tyConDataCons tc)
        | otherwise ->
            foldM (\s a -> check_pos root_name ancestors s neg_seen False fuel a) pos_seen args

    mentions_ancestors ancestors fuel ty0 = go fuel ty0
      where
        go f t = case view_type f t of
          TyConApp tc args ->
            tyConName tc `elemNameSet` ancestors || any (go f) args
          AppTy a b -> go f a || go f b
          TermAppTy _ a -> go f a
          ClassAppTy _ insts dict op _ -> any (go f) (insts ++ [dict, op])
          FunTy _ _ _ a b -> go f a || go f b
          DepFunTy _ b r -> go f (varType b) || go f r
          DepDictTy b r -> go f (varType b) || go f r
          ForAllTy _ (Bndr tv _) b -> go f (tyVarKind tv) || go f b
          ExistsTy _ tv b -> go f (tyVarKind tv) || go f b
          CastTy x _ -> go f x
          TyVarTy _ -> False
          TermVarTy _ -> False
          LitTy _ -> False
          CoercionTy _ -> False

    tyvar_occurs_negatively fuel tc tv =
      if isNewTyCon tc
        then occurs_neg False fuel (snd (newTyConRhs tc))
        else any (\dc -> any (occurs_neg False fuel . scaledThing) (dataConOrigArgTys dc))
                 (tyConDataCons tc)
      where
        occurs_neg neg f t = case view_type f t of
          TyVarTy v -> neg && v == tv
          TermVarTy _ -> False
          LitTy _ -> False
          CoercionTy _ -> False
          CastTy x _ -> occurs_neg neg f x
          AppTy a b -> occurs_neg neg f a || occurs_neg neg f b
          TermAppTy _ a -> occurs_neg neg f a
          ClassAppTy _ insts dict op _ -> any (occurs_neg neg f) (insts ++ [dict, op])
          FunTy _ _ _ a b -> occurs_neg True f a || occurs_neg neg f b
          DepFunTy _ b r -> occurs_neg True f (varType b) || occurs_neg neg f r
          DepDictTy b r -> occurs_neg True f (varType b) || occurs_neg neg f r
          ForAllTy _ (Bndr b _) r -> occurs_neg True f (tyVarKind b) || (b /= tv && occurs_neg neg f r)
          ExistsTy _ b r -> occurs_neg True f (tyVarKind b) || (b /= tv && occurs_neg neg f r)
          TyConApp _ args -> any (occurs_neg neg f) args

    check_datacon_predicative checked fuel dc = do
      mapM_ (\tv -> do
               lk <- infer checked fuel (tyVarKind tv)
               if lk <= logicalLevel0
                 then Right ()
                 else Left (LogicalUniverseViolation (tyVarKind tv)))
            [tv | tv <- dataConExTyCoVars dc, not (isCoVar tv)]
      mapM_ (\sfty -> do
               let fty = scaledThing sfty
               fl <- infer checked fuel fty
               if fl <= logicalLevel0
                 then Right ()
                 else Left (LogicalUniverseViolation fty))
            (dataConOrigArgTys dc)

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

    domain_ok ty = isRight (checkLogicalDomainType (\_ _ -> Nothing) trusted_tcs ty)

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

1. Strict positivity and guarded newtypes: every datatype used in %L must be
   strictly positive (no recursive occurrence to the left of an arrow,
   directly, through mutual recursion, through a contravariant wrapper, or
   under an abstract higher-order type variable) and every recursive newtype
   must be guarded by a boxed data constructor.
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
   @forall (a :: Type)@ inside a @Type@-kinded datatype), and impredicative
   instantiation of L0 parameters with L1+ types (closing Hurkens' paradox).

Declarations imported from ordinary (non-@-XLogicalTypes@) modules are
level-checked and positivity-checked on demand when they cross into %L, so
@base@ and @dependent-base@ remain usable without edits while failing closed
on non-positive, @TRUSTED@, or impredicative declarations.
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
