{-# LANGUAGE DataKinds #-}
{-# LANGUAGE DependentTypes #-}
{-# LANGUAGE PolyKinds #-}
-- Regression test: Typeable requires k :: Type (tcIsLiftedTypeKind), not
-- Constraint (where isLiftedTypeKind is True). GHC must report a missing
-- Typeable instance instead of emitting ill-kinded Typeable @(Eq Int) d.
module TypeableConstraintKindFail where

import Data.Kind (Constraint)
import Type.Reflection (TypeRep, typeRep)

data ProxyC (c :: Constraint) (d :: c) = ProxyC

r :: forall (d :: Eq Int). TypeRep (ProxyC (Eq Int) d)
r = typeRep
