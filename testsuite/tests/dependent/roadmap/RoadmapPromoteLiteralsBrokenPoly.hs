-- Roadmap card promote-literals: an overloaded numeral at an abstract Num type in a type, as 3 :: a in a term.
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapPromoteLiteralsBrokenPoly where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

p :: forall a. Num a => Proxy (3 :: a)
p = Proxy
