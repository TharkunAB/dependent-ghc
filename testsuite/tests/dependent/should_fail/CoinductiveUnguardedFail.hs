{-# LANGUAGE BangPatterns, DependentTypes #-}
module CoinductiveUnguardedFail where

data Nat = Zero | Succ Nat

{-# TOTAL addNat #-}
addNat :: Nat -> Nat -> Nat
addNat Zero     y = y
addNat (Succ x) y = Succ (addNat x y)

{-# COINDUCTIVE Stream #-}
data Stream a = SCons a (Stream a)

{-# TOTAL shead #-}
shead :: Stream a -> a
shead (SCons x _) = x

{-# TOTAL stail #-}
stail :: Stream a -> Stream a
stail (SCons _ xs) = xs

{-# TOTAL mapS #-}
mapS :: (a -> b) -> Stream a -> Stream b
mapS f (SCons x xs) = SCons (f x) (mapS f xs)

{-# TOTAL zipWithS #-}
zipWithS :: (a -> b -> c) -> Stream a -> Stream b -> Stream c
zipWithS f (SCons x xs) (SCons y ys) = SCons (f x y) (zipWithS f xs ys)

{-# TOTAL badSelf #-}
badSelf :: Stream Nat
badSelf = badSelf

{-# TOTAL badDrop #-}
badDrop :: Stream a -> Stream a
badDrop (SCons _ xs) = badDrop xs

{-# TOTAL badTail #-}
badTail :: Stream Nat
badTail = SCons Zero (stail badTail)

{-# TOTAL badMap #-}
badMap :: Stream Nat
badMap = SCons Zero (mapS Succ badMap)

{-# TOTAL badStrictLet #-}
badStrictLet :: Stream Nat
badStrictLet = let !tl = badStrictLet in SCons Zero tl

{-# TOTAL badCase #-}
badCase :: Stream Nat
badCase = SCons Zero (case badCase of SCons x xs -> SCons x xs)

{-# TOTAL badHead #-}
badHead :: Stream Nat
badHead = SCons (shead badHead) badHead

{-# TOTAL badFibs #-}
badFibs :: Stream Nat
badFibs = SCons Zero (SCons (Succ Zero) (zipWithS addNat badFibs (stail badFibs)))
