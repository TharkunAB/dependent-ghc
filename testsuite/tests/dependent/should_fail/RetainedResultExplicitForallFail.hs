{-# LANGUAGE DependentTypes #-}
-- Negative controls for retained-result constructors with explicit outer
-- foralls: existentials, leading contexts, and fixed parameters must still
-- be rejected.
module RetainedResultExplicitForallFail where

import Data.Kind (Type)

data Nat = Z | S Nat
data Box (a :: Type) = MkBox a

-- Existential binder b in an explicit outer forall.
data BadEx (a :: Type) (n :: Nat) where
  MkBadEx :: forall (a :: Type) (b :: Type). foreach (s :: Nat) -> Box b -> BadEx a s

-- Leading class context before foreach.
data BadCtx (a :: Type) (n :: Nat) where
  MkBadCtx :: forall (a :: Type). Eq a => foreach (s :: Nat) -> Box a -> BadCtx a s

-- Result fixes a datatype parameter instead of leaving it an unchanged tyvar.
data BadFix (a :: Type) (n :: Nat) where
  MkBadFix :: forall (a :: Type). foreach (s :: Nat) -> Box a -> BadFix Int s
