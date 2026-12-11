{-# LANGUAGE DataKinds, DependentTypes, GADTs #-}
module MethodLargeElimPoly where

import Data.Type.Equality ((:~:) (Refl))
import Data.Proxy (Proxy)
import MethodLargeElimPolyLib

empty :: result (Empty :: Box Bool) :~: Bool
empty = Refl

full :: forall (b :: Bool). result (Full b) :~: Proxy Bool
full = Refl

other :: forall (c :: Char). result (Full c) :~: Proxy Char
other = Refl
