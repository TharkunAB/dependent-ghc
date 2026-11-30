-- Roadmap card promote-literals: numerals at kind Integer, also negative.
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns, NegativeLiterals #-}
module RoadmapPromoteLiteralsBrokenInteger where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)

a :: Proxy (5 :: Integer)
a = Proxy

b :: Proxy (-5 :: Integer)
b = Proxy
