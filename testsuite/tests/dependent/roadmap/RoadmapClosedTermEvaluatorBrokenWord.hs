-- Roadmap card closed-term-evaluator: a closed call over Word in a type (IMPLEMENTATION-NOTES L6, still open).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapClosedTermEvaluatorBrokenWord where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

addW :: Word -> Word
addW x = x + 1

p :: addW 2 :~: 3
p = Refl
