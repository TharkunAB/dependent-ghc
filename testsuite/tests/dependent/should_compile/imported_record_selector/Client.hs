{-# LANGUAGE DependentTypes #-}
module Client where

import Data.Type.Equality ((:~:)(Refl))
import Provider

type FieldOf (r :: Plain Bool) = field r

project :: forall (b :: Bool). FieldOf ('Plain b False) :~: b
project = Refl

apply :: Plain Bool -> Bool
apply = field
