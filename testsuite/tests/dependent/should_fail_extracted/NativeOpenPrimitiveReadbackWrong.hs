{-# LANGUAGE DependentTypes, MagicHash, TypeFamilies #-}
module NativeOpenPrimitiveReadbackWrong where

import Data.Proxy (Proxy)
import Data.Type.Equality ((:~:)(Refl))
import GHC.Exts (Int#, Word#)
import NativeOpenPrimitiveReadbackProvider (signed (..), unsigned (..), negativeZero (..))

type family IsWrongSigned (i :: Int#) :: Bool where
  IsWrongSigned 7# = True
  IsWrongSigned _ = False

type family IsWrongUnsigned (w :: Word#) :: Bool where
  IsWrongUnsigned 9## = True
  IsWrongUnsigned _ = False

signedProof :: forall (b :: Bool). Proxy b -> IsWrongSigned (signed b) :~: True
signedProof _ = Refl

unsignedProof :: forall (b :: Bool). Proxy b -> IsWrongUnsigned (unsigned b) :~: True
unsignedProof _ = Refl

doubleProof :: forall (b :: Bool). Proxy b -> negativeZero b :~: 0.0##
doubleProof _ = Refl
