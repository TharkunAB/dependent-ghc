{-# LANGUAGE DependentTypes #-}
module RepeatProvider (N (..), Vec (..), repeatVec (..), loopVec (..)) where

data N = Z | S N N

data Vec a (n :: N) where
  VNil :: Vec a Z
  VCons :: N -> a -> Vec a child -> Vec a (S tag child)

repeatVec :: forall a. foreach (n :: N) -> a -> Vec a n
repeatVec Z _ = VNil
repeatVec (S tag child) x = VCons tag x (repeatVec child x)

{-# NOINLINE loopVec #-}
loopVec :: forall a. foreach (n :: N) -> a -> Vec a n
loopVec Z _ = VNil
loopVec (S tag child) x = loopVec (S tag child) x
