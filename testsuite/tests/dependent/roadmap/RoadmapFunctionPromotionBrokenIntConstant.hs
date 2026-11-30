-- Roadmap card function-promotion: a nullary constant of type Int used in a type (IMPLEMENTATION-NOTES L6, still open).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapFunctionPromotionBrokenIntConstant where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

two :: Int
two = 2

addOne :: Int -> Int
addOne x = x + 1

p :: addOne two :~: 3
p = Refl
