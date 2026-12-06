{-# LANGUAGE DependentTypes, StandaloneKindSignatures #-}
module LateConstructorResultKindFail where

import Data.Kind (Type)

data Nat = Z | S Nat
data Fin (n :: Nat) where
  FZ :: forall n. Fin (S n)

-- Transport requires the earlier index refinement to be valid in the telescope;
-- a closed constant refinement (S Z) unrelated to the retained field is rejected.
type AtZ :: forall (n :: Nat) -> Fin n -> Type
data AtZ n i where
  AtZ :: foreach (m :: Nat) -> forall (i :: Fin (S Z)) -> AtZ (S Z) i
