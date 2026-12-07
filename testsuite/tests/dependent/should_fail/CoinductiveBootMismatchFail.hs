{-# LANGUAGE DependentTypes #-}
module CoinductiveBootMismatchFail where

import CoinductiveBootMismatchUse ()

{-# COINDUCTIVE Stream #-}
data Stream a = SCons a (Stream a)
