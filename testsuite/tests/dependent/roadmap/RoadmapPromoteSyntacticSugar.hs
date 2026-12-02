-- Roadmap card promote-syntactic-sugar: direct type-level syntactic sugar (if, sections, \case, ranges, comprehensions).
-- Desired: this module compiles.
-- GHC does not support direct type-level if expressions yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapPromoteSyntacticSugar where

import Data.Type.Equality ((:~:) (Refl))

type Choice = if True then False else True

check :: Choice :~: False
check = Refl
