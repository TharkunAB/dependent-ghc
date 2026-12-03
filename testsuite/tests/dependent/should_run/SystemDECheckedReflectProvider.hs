{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs #-}
{-# LANGUAGE ScopedTypeVariables, TypeFamilies, TypeOperators #-}
module SystemDECheckedReflectProvider (Nat(..), Plus, Vec(..), first, step, fromMatch, reflectEq) where

import qualified Data.Type.Equality as Equality
import GHC.TerminationMode (reflectEq)

data Nat = Z | S Nat

type family Plus (n :: Nat) (m :: Nat) :: Nat where
  Plus 'Z m = m
  Plus ('S n) m = 'S (Plus n m)

data Vec (n :: Nat) a where
  VNil :: Vec 'Z a
  (:>) :: a -> Vec n a -> Vec ('S n) a

first :: Vec ('S n) a -> a
first (x :> _) = x

{-# INLINE step #-}
step :: forall n a. Vec ('S (Plus n 'Z)) a -> Vec (Plus ('S n) 'Z) a
step xs = reflectEq (Equality.Refl :: Plus ('S n) 'Z Equality.:~: 'S (Plus n 'Z)) xs

{-# NOINLINE fromMatch #-}
fromMatch :: forall n a. (Plus n 'Z Equality.:~: n) -> Vec n a -> Vec (Plus n 'Z) a
fromMatch proof xs = case proof of
  Equality.Refl ->
    reflectEq (Equality.Refl :: Plus n 'Z Equality.:~: n)
      (reflectEq (Equality.Refl :: n Equality.:~: Plus n 'Z) xs)
