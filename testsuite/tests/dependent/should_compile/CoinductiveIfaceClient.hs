{-# LANGUAGE DependentTypes #-}
module CoinductiveIfaceClient where

import CoinductiveIfaceProvider

data Nat = Zero | Succ Nat

{-# TOTAL ones #-}
ones :: Stream Nat
ones = repeatS (Succ Zero)

{-# TOTAL firstOne #-}
firstOne :: Nat
firstOne = shead ones

-- Guarded corecursion on an imported coinductive datatype proves
-- ifFixpoint = CoinductiveData round-trips through .hi files.
{-# TOTAL mapS #-}
mapS :: (a -> b) -> Stream a -> Stream b
mapS f (SCons x xs) = SCons (f x) (mapS f xs)

{-# TOTAL takeS #-}
takeS :: Nat -> Stream a -> [a]
takeS Zero     _            = []
takeS (Succ n) (SCons x xs) = x : takeS n xs
