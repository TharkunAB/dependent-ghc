-- Roadmap card promote-classes: Prelude foldr with an unannotated [] reduces in a type (IMPLEMENTATION-NOTES L5, related limit).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns, AllowAmbiguousTypes #-}
module RoadmapPromoteClassesBrokenFoldrNil where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

l1 :: forall (f :: Bool -> Bool -> Bool) (z :: Bool). foldr f z [] :~: z
l1 = Refl
