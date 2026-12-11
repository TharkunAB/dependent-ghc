{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs, LogicalTypes #-}
{-# LANGUAGE ScopedTypeVariables, TypeApplications #-}
module LogicalNewtypeFieldProvider (Box(..), report) where

import Data.Sequence.Internal (Elem)
import GHC.TerminationMode (L)

data Box = Empty | Box (Elem [Bool])
data Tag (value :: Box) where Tag :: Tag value
{-# NOINLINE erased #-}
erased :: forall (value %L :: Box). Tag value
erased = Tag
{-# NOINLINE use #-}
use :: forall (value :: Box). Tag value -> Bool
use Tag = True
{-# NOINLINE report #-}
report :: Box %L -> Bool
report value = use @value (erased @value)
