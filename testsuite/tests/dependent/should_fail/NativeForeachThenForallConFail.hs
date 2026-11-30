{-# LANGUAGE DependentTypes #-}
module NativeForeachThenForallConFail where

import Data.Kind (Type)

data Nat = Z | S Nat

data Vec (a :: Type) (n :: Nat) where
  VNil :: Vec a Z
  VCons :: a -> Vec a n -> Vec a (S n)

-- After a foreach field: a result type variable or a class context fails.
data T a where
  MkT :: foreach (n :: Nat) -> forall a. Vec a n -> T a

data U where
  MkU :: Int -> foreach (n :: Nat) -> forall a. Show a => Vec a n -> U
