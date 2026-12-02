-- | Checks for arguments at logical Core binders.
module GHC.Core.Termination (isFiniteLogicalArgument) where

import GHC.Prelude

import GHC.Core (CoreExpr, Expr(..), collectArgs)
import GHC.Core.DataCon (dataConOrigResTy, dataConRepArgTys, dataConUnivTyVars)
import GHC.Core.Type (isNativeClosedIndexType)
import GHC.Types.Id (isDataConWorkId_maybe)
import GHC.Utils.Misc (equalLength)

-- | Recognize a closed tree of fully applied, monomorphic constructors.
-- The caller checks the ordinary Core type of the expression.
-- See Note [Finite constructor arguments].
isFiniteLogicalArgument :: CoreExpr -> Bool
isFiniteLogicalArgument expr =
  case collectArgs expr of
    (Var worker, fields)
      | Just con <- isDataConWorkId_maybe worker
      , null (dataConUnivTyVars con)
      , isNativeClosedIndexType (dataConOrigResTy con)
      , fields `equalLength` dataConRepArgTys con
      -> all isFiniteLogicalArgument fields
    _ -> False

{- Note [Finite constructor arguments]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
To admit a closed logical natural number, check each field of the
constructor tree. Seeing the outer successor is sufficient for a Haskell
case to select an alternative, but its tail can still be a suspended
computation. A type-correct tree built solely out of saturated constructor
workers of the closed structural domain supplies a finite value.
This judgment also applies when a function ignores its argument.

Restrict this first rule to monomorphic constructors. Then every argument
to the worker represents a field and the recursive check visits all of
them. The closed domain check excludes representation-changing wrappers,
function fields and existential constructors. This rule does not evaluate
a Haskell expression or change its strictness.
-}
