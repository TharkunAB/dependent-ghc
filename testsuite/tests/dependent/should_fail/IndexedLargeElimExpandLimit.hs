{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs, NoListTuplePuns #-}

-- The expansion of a catch-all row can make exponentially many rows. Above
-- a limit, the table declines, so the call stays stuck.
module IndexedLargeElimExpandLimit where

import Data.Kind (Type)
import Data.Type.Equality ((:~:) (Refl))

data Nat = Z | S Nat

data T (n :: Nat) where
  L :: T Z
  N :: T n -> T n -> T (S n)
  M :: T n -> T (S n)

f :: forall (n :: Nat). T n -> Type
f (N (N (N L L) (N L L)) (N (N L L) (N L L))) = Int
f _ = Bool

pM :: f (M L) :~: Bool
pM = Refl
