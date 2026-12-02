{-# LANGUAGE DependentTypes, NegativeLiterals #-}
module NativePolymorphicNegativeNumeralProvider (negative, negativeLarge, reflexive) where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))

negative :: forall a. Num a => Proxy (-3 :: a)
negative = Proxy

negativeLarge :: forall a. Integral a => Proxy (-9223372036854775809 :: a)
negativeLarge = Proxy

reflexive :: forall a. Num a => (-3 :: a) :~: (-3 :: a)
reflexive = Refl
