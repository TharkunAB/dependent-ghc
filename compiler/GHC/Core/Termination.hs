-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination
  ( isFiniteLogicalArgument
  , isFiniteLogicalArgumentIn
  , isFiniteLogicalArgumentWith
  , isFiniteLogicalArgumentInWith
  , isFiniteLogicalFunctionBody
  , isFiniteLogicalIndex
  , isPublishedLogicalConstructorFn
  , logicalConstructorFnSig_maybe
  ) where

import GHC.Prelude

import GHC.Builtin.WiredIn.Types (manyDataConTy, unboxedUnitDataCon, unboxedUnitTy, unmatchableDataConTy)
import GHC.Core (Alt(..), AltCon(..), Bind(..), CoreExpr, Expr(..), collectArgsTicks,
                 collectBinders, isTypeArg, ltAlt, mkApps)
import GHC.Core.Coercion (isReflCo)
import GHC.Core.DataCon (dataConInstArgTys, dataConInstOrigArgTys, dataConOrigArgTys,
                         dataConOrigResTy, dataConRepArgTys, dataConTyCon, dataConUnivTyVars,
                         dataConWorkId)
import GHC.Core.FVs (exprFreeVars)
import GHC.Core.TyCo.Compare (eqType, eqTypes)
import GHC.Core.TyCo.Rep (Coercion(FunCo, SubCo, TransCo, UnivCo, fco_afl, fco_afr, fco_arg,
                                   fco_ma, fco_mult, fco_res),
                          Type(TyConApp, TyVarTy, TermVarTy), UnivCoDeps(NoUnivCoDeps),
                          UnivCoProvenance(SubMultProv), scaledThing)
import GHC.Core.TyCon (isPromotedDataCon_maybe, tyConDataCons)
import GHC.Core.Type (coreView, isManyTy, isNativeClosedIndexType, isOneTy, mkVisFunTyManyU,
                      splitFunTy_maybe, splitTyConApp_maybe, substTyWith)
import GHC.Core.Utils (applyTypeToArgs_maybe, exprType)
import GHC.Data.FastString (fsLit)
import GHC.Types.Basic (isOneShotInfo)
import GHC.Types.Id (Id, idInlinePragma, idMult, idOneShotInfo, isDataConWorkId,
                     isDataConWorkId_maybe, isDataConWrapId, isExportedId, isGlobalId,
                     isJoinId, isWithheldBodyId, mkSysLocal)
import GHC.Types.InlinePragma (isOpaquePragma)
import GHC.Types.Tickish (tickishCounts)
import GHC.Types.Unique (mkUniqueGrimilyWithTag)
import GHC.Types.Var (Var, isFUNArg, isLocalId, isNonCoVarId, isTyVar, varType)
import GHC.Types.Var.Env (VarEnv, emptyVarEnv, extendInScopeSet, extendVarEnv,
                          extendVarEnvList, lookupVarEnv, mkInScopeSet, uniqAway)
import GHC.Types.Var.Set (mkVarSet, unionVarSet)
import GHC.Utils.Misc (equalLength, splitAtList)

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
-- published nonrecursive constructor functions supplied by @lookup_fn@.
-- See Note [Published logical constructor functions].
isFiniteLogicalArgumentWith :: (Id -> Maybe CoreExpr) -> (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgumentWith lookup_fn in_scope expr =
    check emptyVarEnv expr
  where
    check locals value = case collectArgsTicks (not . tickishCounts) value of
      (Var v, [], _)
        | finiteValue locals v -> True
        | isGlobalId v
        , not (isDataConWorkId v)
        , not (isDataConWrapId v)
        , not (isWithheldBodyId v)
        , not (isOpaquePragma (idInlinePragma v))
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
        | isGlobalId fun
        , not (isDataConWorkId fun)
        , not (isDataConWrapId fun)
        , not (isWithheldBodyId fun)
        , not (isOpaquePragma (idInlinePragma fun))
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
  && isJust (logicalConstructorFnSig_maybe (varType v))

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
isFiniteLogicalFunctionBody domains res_ty body
  | null domains || not (all isNativeClosedIndexType (res_ty : domains))
  = False
  | otherwise
  = go emptyVarEnv [] domains body
  where
    strip (Tick t e) | not (tickishCounts t)         = strip e
    strip (Cast e co) | isMultiplicityWeakeningCo co = strip e
    strip e                                          = e

    go bound bound_list doms expr = case strip expr of
      Let (NonRec v rhs) inner
        | isNonCoVarId v
        , not (isJoinId v)
        -> let finite = isFiniteLogicalArgumentIn bound rhs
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
                              && isFiniteLogicalArgumentIn bound' applied
           Nothing -> False

-- | Check a type-level operand at its expected closed structural kind.
-- The scope predicate identifies variables introduced with logical evidence.
-- See Note [Finite constructor arguments].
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
