{-# LANGUAGE MagicHash, TypeFamilies #-}
module NativeDataFamilyPrimitiveProvider (Entry(..), value) where

import GHC.Exts (Int(I#), Int#, Word(W#), Word#)

data family Entry a
data instance Entry Bool = Signed Int# | Unsigned Word#

value :: Entry Bool -> Integer
value (Signed n) = toInteger (I# n)
value (Unsigned n) = toInteger (W# n)
