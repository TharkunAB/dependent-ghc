{-# LANGUAGE DependentTypes, LinearTypes #-}
module Client where

import Data.Type.Equality ((:~:)(Refl))
import Provider

type FieldOf (r :: Plain Bool) = field r

project :: forall (b :: Bool). FieldOf ('Plain b False) :~: b
project = Refl

apply :: Plain Bool -> Bool
apply = field

applyLinear :: Plain Bool %1 -> Bool
applyLinear r = field r

wrapped :: Plain a -> Maybe a
wrapped r = Just (field r)
