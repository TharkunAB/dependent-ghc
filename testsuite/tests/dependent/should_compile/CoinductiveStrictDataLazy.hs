{-# LANGUAGE DependentTypes, StrictData #-}
module CoinductiveStrictDataLazy where

-- Explicit '~' keeps the recursive field lazy under StrictData.
{-# COINDUCTIVE Stream #-}
data Stream a = SCons a ~(Stream a)

{-# TOTAL repeatS #-}
repeatS :: a -> Stream a
repeatS x = SCons x (repeatS x)
