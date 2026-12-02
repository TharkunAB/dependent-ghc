{-# LANGUAGE DependentTypes, MagicHash, TypeFamilies #-}
module Main where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))
import GHC.Exts (Int(I#), Int#, Word(W#), Word#)
import NativeOpenPrimitiveReadbackProvider (signed (..), unsigned (..))

type family IsSigned (i :: Int#) :: Bool where
  IsSigned (-7#) = True
  IsSigned _ = False

type family IsUnsigned (w :: Word#) :: Bool where
  IsUnsigned 8## = True
  IsUnsigned _ = False

signedProof :: forall (b :: Bool). Proxy b -> IsSigned (signed b) :~: True
signedProof _ = Refl

unsignedProof :: forall (b :: Bool). Proxy b -> IsUnsigned (unsigned b) :~: True
unsignedProof _ = Refl

main :: IO ()
main = case (signedProof @True Proxy, unsignedProof @False Proxy) of
  (Refl, Refl) -> print (I# (signed True), W# (unsigned False))
