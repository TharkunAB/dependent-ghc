{-# LANGUAGE DependentTypes #-}
module CoinductiveBoot where

import CoinductiveBootUse ()

{-# COINDUCTIVE Stream #-}
data Stream a = SCons a (Stream a)

{-# TOTAL repeatS #-}
repeatS :: a -> Stream a
repeatS x = SCons x (repeatS x)
