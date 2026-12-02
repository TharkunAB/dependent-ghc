-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination (isFiniteLogicalArgument) where

import GHC.Prelude

import GHC.Core (CoreExpr, Expr(..), collectArgs)
import GHC.Core.DataCon (dataConOrigResTy, dataConRepArgTys, dataConUnivTyVars)
import GHC.Core.TyCo.Rep (Type(TyConApp))
import GHC.Core.Type (isNativeClosedIndexType)
import GHC.Types.Id (Id, isDataConWorkId_maybe, isLocalId)
import GHC.Types.Unique.Set (addOneToUniqSet, elementOfUniqSet, emptyUniqSet)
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
