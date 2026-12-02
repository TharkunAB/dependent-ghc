{-# LANGUAGE DependentTypes, TypeFamilies #-}
module Main where

import Data.Type.Equality ((:~:)(Refl))
import Data.Proxy (Proxy(..))
import NativeRetainedFamilyProvider

type family Unwrap (x :: Envelope Bool) :: Bool where
  Unwrap ('Wrap b) = b

both :: (Unwrap ('Wrap False) :~: False, Unwrap ('Wrap True) :~: True)
both = (Refl, Refl)

value :: Envelope Bool -> Bool
value (Wrap b) = b

discard :: Envelope Bool -> Int
discard (Wrap _) = 7

type family Reveal (x :: Parcel Bool) :: Bool where
  Reveal ('Early @a b _) = b
  Reveal ('Late b @a _) = b
  Reveal ('Required b a _) = b

type family FromEvidence (x :: Evidence n) :: Bool where
  FromEvidence ('Equal b) = b

early :: Reveal ('Early @Int True 'Proxy) :~: True
early = Refl

late :: Reveal ('Late False @Int 'Proxy) :~: False
late = Refl

required :: Reveal ('Required True Int 'Proxy) :~: True
required = Refl

proof :: FromEvidence ('Equal True :: Evidence True) :~: True
proof = Refl

reveal :: Parcel Bool -> Bool
reveal (Early b _) = b
reveal (Late b @a _) = b
reveal (Required b a _) = b

fromEvidence :: Evidence n -> Bool
fromEvidence (Equal b) = b

main :: IO ()
main = case (both, early, late, required, proof) of
  ((Refl, Refl), Refl, Refl, Refl, Refl) -> do
    print (map (value . hold) [False, True], discard (hold (error "forced Bool")))
    print (reveal (Early @Int True Proxy), reveal (Late False @Int Proxy),
           reveal (Required True Int Proxy), fromEvidence (Equal False :: Evidence False))
