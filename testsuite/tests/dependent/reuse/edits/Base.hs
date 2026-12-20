{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module Base where

import Data.Type.Equality ((:~:)(Refl))

data Nat = Z | S Nat

plus :: Nat -> Nat -> Nat
plus Z     m = m
plus (S n) m = S (plus n m)

class Grow a where
  grow :: a -> a

instance Grow Nat where
  grow n = S n

-- The type has a method, so a use of this proof depends on the rules for 'grow'.
grown :: grow Z :~: S Z
grown = Refl
