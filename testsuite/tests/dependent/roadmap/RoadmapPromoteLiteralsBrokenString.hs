-- Roadmap card promote-literals: a string literal at kind String is the list of its characters (GHC #10776).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module RoadmapPromoteLiteralsBrokenString where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

type S :: String
type S = "ab"

eq :: S :~: ['a', 'b']
eq = Refl
