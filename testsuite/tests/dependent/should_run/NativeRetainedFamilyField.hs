{-# LANGUAGE DependentTypes, TypeFamilies #-}
module Main where

import Data.Type.Equality ((:~:)(Refl))
import NativeRetainedFamilyProvider

type family Unwrap (x :: Envelope Bool) :: Bool where
  Unwrap ('Wrap b) = b

both :: (Unwrap ('Wrap False) :~: False, Unwrap ('Wrap True) :~: True)
both = (Refl, Refl)

value :: Envelope Bool -> Bool
value (Wrap b) = b

discard :: Envelope Bool -> Int
discard (Wrap _) = 7

main :: IO ()
main = case both of
  (Refl, Refl) ->
    print (map (value . hold) [False, True], discard (hold (error "forced Bool")))
