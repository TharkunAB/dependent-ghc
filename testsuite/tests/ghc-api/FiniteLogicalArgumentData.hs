module FiniteLogicalArgumentData where

data Nat = Z | S Nat
data Pair = Pair Nat Nat

cycleNat :: Nat
cycleNat = S cycleNat
