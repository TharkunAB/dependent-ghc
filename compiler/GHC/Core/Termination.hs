-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination (isFiniteLogicalArgument, isFiniteLogicalIndex) where

import GHC.Prelude

import GHC.Core (CoreExpr, Expr(..), collectArgs)
import GHC.Core.DataCon (dataConOrigArgTys, dataConOrigResTy, dataConRepArgTys, dataConUnivTyVars)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (Type(TyConApp, TyVarTy, TermVarTy), scaledThing)
import GHC.Core.TyCon (isPromotedDataCon_maybe)
import GHC.Core.Type (isNativeClosedIndexType)
import GHC.Types.Id (Id, isDataConWorkId_maybe, isLocalId)
import GHC.Types.Unique.Set (addOneToUniqSet, elementOfUniqSet, emptyUniqSet)
import GHC.Types.Var (Var, isTyVar, varType)
import GHC.Utils.Misc (equalLength)

-- | Recognize a tree of fully applied monomorphic constructors and
-- variables whose lexical binders establish the logical judgment.
-- The caller checks the ordinary Core type of the expression.
-- See Note [Finite constructor arguments].
isFiniteLogicalArgument :: (Id -> Bool) -> CoreExpr -> Bool
isFiniteLogicalArgument in_scope expr = case check emptyUniqSet expr of
    Nothing -> False
    Just _  -> True
  where
    check seen value = case collectArgs value of
      (Var v, []) | isLocalId v && in_scope v -> Just seen
      (Var worker, fields)
        | Just con <- isDataConWorkId_maybe worker
        , null (dataConUnivTyVars con)
        , Just seen' <- checkDomain seen (dataConOrigResTy con)
        , fields `equalLength` dataConRepArgTys con
        -> checkFields seen' fields
      _ -> Nothing

    checkFields seen [] = Just seen
    checkFields seen (field : fields) = case check seen field of
      Nothing    -> Nothing
      Just seen' -> checkFields seen' fields

    checkDomain seen ty@(TyConApp tc [])
      | tc `elementOfUniqSet` seen = Just seen
      | isNativeClosedIndexType ty = let seen' = addOneToUniqSet seen tc
                                     in seen' `seq` Just seen'
      | otherwise = Nothing
    checkDomain seen ty
      | isNativeClosedIndexType ty = Just seen
      | otherwise = Nothing

-- | Check a type-level operand at its expected closed structural kind.
-- The scope predicate identifies variables introduced with logical evidence.
-- See Note [Finite constructor arguments].
isFiniteLogicalIndex :: (Var -> Bool) -> Type -> Type -> Bool
isFiniteLogicalIndex in_scope domain index =
    isNativeClosedIndexType domain && check domain index
  where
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
logical argument. Consult the binding occurrence in the lexical context.
This judgment also applies when a function ignores its argument.

At the type level, the input must have a promoted constructor at each
node or a logical variable from the context. Compare each constructor
with the declared field kind. This rules out ill-kinded subtrees when
reading an interface. Visiting the original operand avoids reducing
type families or using a source termination annotation as evidence.

Restrict this first rule to monomorphic constructors. Then every argument
to the worker represents a field and the recursive check visits all of
them. The closed domain check excludes representation-changing wrappers,
function fields and existential constructors. This rule does not evaluate
a Haskell expression or change its strictness.

The structural domain check walks the datatype schema. Cache successful
checks of bare, unapplied type constructors for one argument traversal.
A type constructor identifies the complete input to the check in this
case. For other types, check the exact result type each time. Check the
constructor worker, arity, fields, and lexical scope at every occurrence.
-}
