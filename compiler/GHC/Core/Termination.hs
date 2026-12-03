-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination (isFiniteLogicalArgument, isFiniteLogicalArgumentIn, isFiniteLogicalIndex) where

import GHC.Prelude

import GHC.Core (Alt(..), AltCon(..), Bind(..), CoreExpr, Expr(..), collectArgsTicks, isTypeArg)
import GHC.Core.Coercion (isReflCo)
import GHC.Core.DataCon (dataConInstArgTys, dataConOrigArgTys, dataConOrigResTy, dataConRepArgTys, dataConTyCon, dataConUnivTyVars)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (Type(TyConApp, TyVarTy, TermVarTy), scaledThing)
import GHC.Core.TyCon (isPromotedDataCon_maybe, tyConDataCons)
import GHC.Core.Type (coreView, isNativeClosedIndexType, splitTyConApp_maybe, substTyWith)
import GHC.Core.Utils (exprType)
import GHC.Types.Id (Id, isDataConWorkId_maybe, isJoinId)
import GHC.Types.Tickish (tickishCounts)
import GHC.Types.Unique.Set (addOneToUniqSet, elementOfUniqSet, emptyUniqSet)
import GHC.Types.Var (Var, isLocalId, isNonCoVarId, isTyVar, varType)
import GHC.Types.Var.Env (VarEnv, emptyVarEnv, extendVarEnv, extendVarEnvList, lookupVarEnv)
import GHC.Utils.Misc (equalLength)

import Control.Monad (guard)
import Data.Maybe (fromMaybe, isJust)

-- | Recognize a tree of fully applied constructors of closed types and
-- variables whose lexical binders establish the logical judgment.
-- The caller checks the ordinary Core type of the expression.
-- See Note [Finite constructor arguments].
isFiniteLogicalArgument :: (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgument in_scope expr =
    isJust (check emptyUniqSet emptyVarEnv expr)
  where
    check seen locals value = case collectArgsTicks (not . tickishCounts) value of
      (Var v, [], _)
        | fromMaybe (in_scope v) (lookupVarEnv locals v) -> Just seen
      (Var worker, args, _)
        | Just con <- isDataConWorkId_maybe worker
        , let (type_args, fields) = span isTypeArg args
              actuals = [ty | Type ty <- type_args]
              univs = dataConUnivTyVars con
              res = dataConOrigResTy con
        , univs `equalLength` actuals
        , Just seen' <- checkDomain seen
            (if null univs then res else substTyWith univs actuals res)
        , fields `equalLength` dataConRepArgTys con
        -> do seen'' <- checkFields seen' locals fields
              guard (null univs || and (zipWith fieldType fields (dataConInstArgTys con actuals)))
              return seen''
      (Let (Rec [(v, rhs)]) (Var result), [], _)
        | isNonCoVarId v, not (isJoinId v), result == v
        -> check seen (extendVarEnv locals v False) rhs
      (Let (NonRec v rhs) body, [], _)
        | isNonCoVarId v, not (isJoinId v)
        -> let finite = isJust (check seen locals rhs)
           in check seen (extendVarEnv locals v finite) body
      (Case scrut b _ alts, [], _)
        | isNonCoVarId b
        , Just (tc, actuals) <- splitTyConApp_maybe (varType b)
        , Just seen' <- checkDomain seen (varType b)
        , exhaustive tc alts
        -> do seen'' <- check seen' locals scrut
              checkAlts tc actuals seen'' (extendVarEnv locals b True) alts
      (Cast body co, [], _) | isReflCo co -> check seen locals body
      _ -> Nothing

    checkFields seen _ [] = Just seen
    checkFields seen locals (field : fields) = case check seen locals field of
      Nothing    -> Nothing
      Just seen' -> checkFields seen' locals fields

    fieldType expr ty = exprType expr `eqType` scaledThing ty

    -- See Note [Finite constructor arguments].
    exhaustive _ [] = False
    exhaustive _ (Alt DEFAULT [] _ : alts) = all (isJust . alternative) alts
    exhaustive tc alts = Just (tyConDataCons tc) == traverse alternative alts
    alternative (Alt (DataAlt con) _ _) = Just con
    alternative _ = Nothing

    checkAlts _ _ seen _ [] = Just seen
    checkAlts tc actuals seen locals (Alt con fields rhs : alts) = do
      branch_locals <- case con of
        DEFAULT | null fields -> Just locals
        DataAlt dc
          | dataConTyCon dc == tc
          , dataConUnivTyVars dc `equalLength` actuals
          , let types = if null actuals then dataConRepArgTys dc else dataConInstArgTys dc actuals
          , equalLength fields types && and (zipWith validField fields types)
          -> Just (extendVarEnvList locals [(v, True) | v <- fields])
        _ -> Nothing
      seen' <- check seen branch_locals rhs
      checkAlts tc actuals seen' locals alts

    validField v field =
      isNonCoVarId v && not (isJoinId v) && varType v `eqType` scaledThing field

    checkDomain seen ty@(TyConApp tc [])
      | tc `elementOfUniqSet` seen = Just seen
      | isNativeClosedIndexType ty = let seen' = addOneToUniqSet seen tc
                                     in seen' `seq` Just seen'
      | otherwise = Nothing
    checkDomain seen ty
      | isNativeClosedIndexType ty = Just seen
      | otherwise = Nothing

-- | Consult the finite values established by enclosing Core binders.
isFiniteLogicalArgumentIn :: VarEnv Bool -> CoreExpr -> Bool
isFiniteLogicalArgumentIn env = isFiniteLogicalArgument (fromMaybe False . lookupVarEnv env)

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
    check expected (TyConApp tc fields)
      | Just con <- isPromotedDataCon_maybe tc
      , null (dataConUnivTyVars con)
      , dataConOrigResTy con `eqType` expected
      = checkFields (dataConOrigArgTys con) fields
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

An exhaustive case on a closed monomorphic structural type preserves
finiteness if the scrutinee and each branch have finite values. The finite
scrutinee supplies a premise for the case binder and for the fields of its
matched constructor. Match these field binders against the constructor's
representation types. Keep their premises in that branch only. The
alternatives must cover all constructors or include a default. An empty
case supplies no value. This check introduces no strictness in Core.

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
wrappers, function fields and existential constructors. Type-level operands
and case evidence still use monomorphic constructors. This rule does not
evaluate a Haskell expression or change its strictness.

The structural domain check walks the datatype schema. Cache successful
checks of bare, unapplied type constructors for one argument traversal.
A type constructor identifies the complete input to the check in this
case. For other types, check the exact result type each time. Check the
constructor worker, arity, fields, and lexical scope at every occurrence.
-}
