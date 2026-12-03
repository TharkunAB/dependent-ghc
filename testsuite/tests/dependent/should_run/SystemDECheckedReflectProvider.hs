{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs #-}
{-# LANGUAGE ScopedTypeVariables, TypeFamilies, TypeOperators #-}
module SystemDECheckedReflectProvider (Nat(..), Plus, Vec(..), first, step, fromMatch, composed, liftApplication, shared, reflectEq) where

import qualified Data.Type.Equality as Equality
import GHC.TerminationMode (reflectEq)

data Nat = Z | S Nat

{-# NOINLINE shared #-}
shared :: forall a b. (a Equality.:~: b) -> a -> b
shared proof value = case proof of
  Equality.Refl -> reflectEq
    (let forward = (Equality.Refl :: a Equality.:~: b)
         back = Equality.sym forward
     in Equality.trans (Equality.trans forward back) forward) value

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

{-# NOINLINE composed #-}
composed :: forall a b c. (a Equality.:~: b) -> (b Equality.:~: c) -> a -> c
composed ab bc x = case ab of
  Equality.Refl -> case bc of
    Equality.Refl -> reflectEq
      (Equality.trans (Equality.sym (Equality.Refl :: b Equality.:~: a))
                      (Equality.Refl :: b Equality.:~: c)) x

{-# NOINLINE liftApplication #-}
liftApplication :: forall f g a b. (f Equality.:~: g) -> (a Equality.:~: b) -> f a -> g b
liftApplication fg ab xs = case fg of
  Equality.Refl -> case ab of
    Equality.Refl -> reflectEq
      (Equality.apply (Equality.Refl :: f Equality.:~: g)
                      (Equality.Refl :: a Equality.:~: b)) xs
