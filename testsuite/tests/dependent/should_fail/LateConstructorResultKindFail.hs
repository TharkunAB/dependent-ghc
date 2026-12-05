{-# LANGUAGE DependentTypes, StandaloneKindSignatures #-}
module LateConstructorResultKindFail where

import Data.Kind (Type)

data Nat = Z | S Nat
data Fin (n :: Nat) where
  FS :: Fin n -> Fin (S n)

-- Transport is restricted to a late binder as the full result index.
type At :: forall (n :: Nat) -> Fin n -> Type
data At n i where
  At :: foreach (n :: Nat) -> forall (i :: Fin n) -> At (S n) (FS i)
