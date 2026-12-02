{-# LANGUAGE DependentTypes #-}
module LateConstructorResultKindFail where

data Nat = Z | S Nat

data Fin (n :: Nat) where
  FZ :: Fin (S n)

-- The retained n would change the kind of the late result index.
data At (n :: Nat) (i :: Fin n) where
  At :: foreach (n :: Nat) -> forall (i :: Fin n) -> At n i
