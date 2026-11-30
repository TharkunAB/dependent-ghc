-- Roadmap card promote-unboxed-types: a type family over the unlifted kind Int# (GHC #14180).
-- Desired: this module compiles.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns, MagicHash, TypeFamilies #-}
module RoadmapPromoteUnboxedTypesBrokenUnliftedKind where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)
import GHC.Exts (Int#)

type family IsZero (x :: Int#) :: Bool where
  IsZero 0# = True
  IsZero _ = False
