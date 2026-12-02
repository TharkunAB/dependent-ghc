{-# LANGUAGE Modifiers #-}
{-# LANGUAGE NoDependentTypes #-}
{-# OPTIONS_GHC -Wno-unrecognised-modifiers #-}

module SystemDEProgrammaticOff (keepExistingArrow) where

import GHC.Matchability (U)
import qualified GHC.TerminationMode as Mode

keepExistingArrow :: Int %Mode.P %Mode.P %U -> Int
keepExistingArrow x = x
