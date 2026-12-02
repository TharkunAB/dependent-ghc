{-# LANGUAGE DependentTypes, MagicHash #-}
module NativeOpenPrimitiveReadbackProvider (signed (..), unsigned (..)) where

import GHC.Exts (Int#, Word#)

signed :: Bool -> Int#
signed _ = -7#

unsigned :: Bool -> Word#
unsigned _ = 8##
