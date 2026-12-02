{-# LANGUAGE DependentTypes, MagicHash, TypeFamilies #-}
module Main where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))
import GHC.Exts (Char(C#), Double(D#), Float(F#), Int(I#), Int#, Word(W#), Word#)
import NativeOpenPrimitiveReadbackProvider
  (signed (..), unsigned (..), character (..), fraction (..), negativeZero (..))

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

characterProof :: forall (b :: Bool). Proxy b -> character b :~: 'q'#
characterProof _ = Refl

floatProof :: forall (b :: Bool). Proxy b -> fraction b :~: 1.5#
floatProof _ = Refl

doubleProof :: forall (b :: Bool). Proxy b -> negativeZero b :~: -0.0##
doubleProof _ = Refl

main :: IO ()
main = case ( signedProof @True Proxy, unsignedProof @False Proxy
            , characterProof @True Proxy, floatProof @False Proxy, doubleProof @True Proxy ) of
  (Refl, Refl, Refl, Refl, Refl) ->
    print (I# (signed True), W# (unsigned False), C# (character True)
          , F# (fraction False), isNegativeZero (D# (negativeZero True)))
