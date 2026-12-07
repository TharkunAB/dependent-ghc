{-# LANGUAGE DataKinds, DependentTypes #-}
module CoinductiveBisim where

import Data.Type.Equality ((:~:) (Refl))

{-# COINDUCTIVE Stream #-}
data Stream a = SCons a (Stream a)

{-# TOTAL shead #-}
shead :: Stream a -> a
shead (SCons x _) = x

{-# TOTAL stail #-}
stail :: Stream a -> Stream a
stail (SCons _ xs) = xs

{-# TOTAL eqSym #-}
eqSym :: a :~: b -> b :~: a
eqSym Refl = Refl

{-# COINDUCTIVE Bisim #-}
data Bisim a (xs :: Stream a) (ys :: Stream a) =
  MkBisim (shead xs :~: shead ys) (Bisim a (stail xs) (stail ys))

{-# TOTAL bisimRefl #-}
bisimRefl :: forall a. foreach (xs :: Stream a) -> Bisim a xs xs
bisimRefl (SCons _ xs) = MkBisim Refl (bisimRefl xs)

{-# TOTAL bisimSym #-}
bisimSym :: forall a. foreach (xs :: Stream a) -> foreach (ys :: Stream a)
         -> Bisim a xs ys -> Bisim a ys xs
bisimSym (SCons _ xs) (SCons _ ys) (MkBisim eq tl) =
  MkBisim (eqSym eq) (bisimSym xs ys tl)
