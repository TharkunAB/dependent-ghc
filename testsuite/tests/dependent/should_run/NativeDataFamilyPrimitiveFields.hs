{-# LANGUAGE DependentTypes, MagicHash, TypeFamilies #-}
module Main where

import Data.Type.Equality ((:~:)(Refl))
import NativeDataFamilyPrimitiveProvider

type family IsSeven (x :: Entry Bool) :: Bool where
  IsSeven ('Signed 7#) = True
  IsSeven ('Unsigned 7##) = True
  IsSeven x = False

signed :: IsSeven ('Signed 7#) :~: True
signed = Refl

unsigned :: IsSeven ('Unsigned 7##) :~: True
unsigned = Refl

other :: IsSeven ('Unsigned 8##) :~: False
other = Refl

main :: IO ()
main = case (signed, unsigned, other) of
  (Refl, Refl, Refl) -> print (value (Signed 7#), value (Unsigned 8##))
