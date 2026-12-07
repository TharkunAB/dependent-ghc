{-# LANGUAGE GHC2024, DependentTypes, ImpredicativeTypes #-}
module DependentImpredicativeQuickLookFail where

import Data.Kind (Type)

data Nat = Z | S Nat

data Vec :: Nat -> Type -> Type where
  VNil  :: Vec Z a
  VCons :: a -> Vec n a -> Vec (S n) a

contra :: ((forall a. foreach (n :: Nat) -> Vec n a -> Nat) -> Nat) -> Nat
contra k = k (\n _ -> n)

bad :: Nat
bad = contra (\f -> f (S Z) (VCons (1 :: Int) VNil))
