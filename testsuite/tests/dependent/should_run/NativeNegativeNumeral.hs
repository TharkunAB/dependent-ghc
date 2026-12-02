{-# LANGUAGE DependentTypes, NegativeLiterals, StandaloneKindSignatures #-}
module Main where

import Data.Type.Equality ((:~:)(Refl))
import SignedNumeral (Signed(..), toSigned)

type MinusThree :: Signed
type MinusThree = -3

negativeThree :: MinusThree :~: 'Negative 2
negativeThree = Refl

positiveThree :: (3 :: Signed) :~: 'Nonnegative 3
positiveThree = Refl

main :: IO ()
main = case (negativeThree, positiveThree) of
  (Refl, Refl) -> print (toSigned (-3 :: Signed), toSigned (3 :: Signed))
