{-# LANGUAGE Modifiers #-}
{-# LANGUAGE NoDependentTypes, NoLogicalEquality #-}
{-# OPTIONS_GHC -Wno-unrecognised-modifiers #-}

module SystemDEProgrammaticOff (keepExistingArrow) where

import GHC.Matchability (U)

keepExistingArrow :: Int %U -> Int
keepExistingArrow x = x
