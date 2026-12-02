{-# LANGUAGE DependentTypes, MagicHash #-}
module NativeOpenPrimitiveReadbackProvider
  ( signed (..), unsigned (..), character (..), fraction (..), negativeZero (..) ) where

import GHC.Exts (Char#, Double#, Float#, Int#, Word#)

signed :: Bool -> Int#
signed _ = -7#

unsigned :: Bool -> Word#
unsigned _ = 8##

character :: Bool -> Char#
character _ = 'q'#

fraction :: Bool -> Float#
fraction _ = 1.5#

negativeZero :: Bool -> Double#
negativeZero _ = -0.0##
