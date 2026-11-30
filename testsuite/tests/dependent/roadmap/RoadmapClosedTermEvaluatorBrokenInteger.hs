-- Roadmap card closed-term-evaluator: a closed call over Integer in a type (IMPLEMENTATION-NOTES L6, still open).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapClosedTermEvaluatorBrokenInteger where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

addI :: Integer -> Integer
addI x = x + 1

p :: addI 2 :~: 3
p = Refl
