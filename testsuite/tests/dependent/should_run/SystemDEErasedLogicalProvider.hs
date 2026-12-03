{-# LANGUAGE DataKinds, DependentTypes, ScopedTypeVariables, TypeApplications #-}
module SystemDEErasedLogicalProvider (Colour(..), checked, forward) where

import Data.Proxy (Proxy(..))
import GHC.TerminationMode (L)

data Colour = Red | Green

checked :: forall (c %L :: Colour). Proxy c
checked = Proxy

forward :: forall (c %L :: Colour). Proxy c
forward = checked @c
