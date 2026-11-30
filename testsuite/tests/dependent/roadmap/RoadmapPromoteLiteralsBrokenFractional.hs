-- Roadmap card promote-literals: a fractional literal at kind Double, in a type and as a retained argument.
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapPromoteLiteralsBrokenFractional where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

a :: Proxy (2.5 :: Double)
a = Proxy

f :: foreach (d :: Double) -> Proxy d -> Double
f d _ = d * 2

r :: Double
r = f 2.5 (Proxy :: Proxy 2.5)
