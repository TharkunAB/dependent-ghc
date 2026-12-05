-- Roadmap card closed-term-evaluator: a closed call of a function that converts with fromIntegral.
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapClosedTermEvaluatorBrokenFromIntegral where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)
import Numeric.Natural (Natural)

countN :: List Bool -> Natural
countN xs = fromIntegral (length xs)

p :: countN [True, False] :~: 2
p = Refl
