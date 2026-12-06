{-# LANGUAGE DependentTypes #-}
module CoinductiveStream where

data Nat = Zero | Succ Nat

{-# TOTAL addNat #-}
addNat :: Nat -> Nat -> Nat
addNat Zero     y = y
addNat (Succ x) y = Succ (addNat x y)

{-# COINDUCTIVE Stream #-}
data Stream a = SCons
  { shead :: a
  , stail :: Stream a
  }

{-# COINDUCTIVE StepStream #-}
data StepStream a
  = Emit a (StepStream a)
  | Skip (StepStream a)

{-# COINDUCTIVE EvenS #-}
{-# COINDUCTIVE OddS #-}
data EvenS a = ECons a (OddS a)
data OddS  a = OCons a (EvenS a)

{-# COINDUCTIVE CoList #-}
data CoList a
  = CoNil
  | CoCons a (CoList a)

{-# COINDUCTIVE CoTree #-}
data CoTree a = MkCoTree a (Nat -> CoTree a)

-- Strict non-recursive field is allowed on a coinductive datatype.
{-# COINDUCTIVE StrictHeadStream #-}
data StrictHeadStream a = SHCons !a (StrictHeadStream a)

{-# TOTAL zeros #-}
zeros :: Stream Nat
zeros = SCons Zero zeros

{-# TOTAL repeatS #-}
repeatS :: a -> Stream a
repeatS x = SCons x (repeatS x)

{-# TOTAL repeatSWhere #-}
repeatSWhere :: a -> Stream a
repeatSWhere x = go
  where
    go = SCons x go

{-# TOTAL iterateS #-}
iterateS :: (a -> a) -> a -> Stream a
iterateS f x = SCons x (iterateS f (f x))

{-# TOTAL mapS #-}
mapS :: (a -> b) -> Stream a -> Stream b
mapS f (SCons x xs) = SCons (f x) (mapS f xs)

{-# TOTAL zipWithS #-}
zipWithS :: (a -> b -> c) -> Stream a -> Stream b -> Stream c
zipWithS f (SCons x xs) (SCons y ys) = SCons (f x y) (zipWithS f xs ys)

{-# TOTAL filterStep #-}
filterStep :: (a -> Bool) -> Stream a -> StepStream a
filterStep p (SCons x xs)
  | p x       = Emit x (filterStep p xs)
  | True      = Skip   (filterStep p xs)

{-# TOTAL altS #-}
altS :: a -> a -> Stream a
altS x y = SCons x (SCons y (altS x y))

{-# TOTAL evensS #-}
evensS :: a -> EvenS a
evensS x = ECons x (oddsS x)

{-# TOTAL oddsS #-}
oddsS :: a -> OddS a
oddsS x = OCons x (evensS x)

{-# TOTAL fromListCo #-}
fromListCo :: [a] -> CoList a
fromListCo []       = CoNil
fromListCo (x : xs) = CoCons x (fromListCo xs)

{-# TOTAL constTree #-}
constTree :: a -> CoTree a
constTree x = MkCoTree x (\_ -> constTree x)

{-# TOTAL repeatSH #-}
repeatSH :: a -> StrictHeadStream a
repeatSH x = SHCons x (repeatSH x)

-- Finite inductive consumption of a coinductive stream via Nat.
{-# TOTAL takeS #-}
takeS :: Nat -> Stream a -> [a]
takeS Zero     _            = []
takeS (Succ n) (SCons x xs) = x : takeS n xs

{-# TOTAL ones #-}
ones :: Stream Nat
ones = repeatS (Succ Zero)

{-# TOTAL firstOne #-}
firstOne :: Nat
firstOne = shead ones

{-# TOTAL take3 #-}
take3 :: [Nat]
take3 = takeS (Succ (Succ (Succ Zero))) (zipWithS addNat zeros ones)
