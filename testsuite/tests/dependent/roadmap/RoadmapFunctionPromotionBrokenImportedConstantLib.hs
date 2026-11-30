-- Library module for the test RoadmapFunctionPromotionBrokenImportedConstant.
{-# LANGUAGE DependentTypes #-}
module RoadmapFunctionPromotionBrokenImportedConstantLib where

data Nat = Z | S Nat

two :: Nat
two = S (S Z)
