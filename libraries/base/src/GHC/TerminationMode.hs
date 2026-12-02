{-# LANGUAGE Safe #-}

-- | Type-level termination modes. Use 'L' for the logical mode and 'P' for
-- the programmatic mode.
module GHC.TerminationMode
  ( TerminationMode (..)
  , L
  , P
  ) where

import GHC.Internal.Types (TerminationMode(..))

-- | The logical mode.
type L = Logical

-- | The programmatic mode.
type P = Programmatic
