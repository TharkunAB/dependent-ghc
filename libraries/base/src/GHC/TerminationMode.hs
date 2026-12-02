{-# LANGUAGE Safe #-}
{-# LANGUAGE TypeData #-}

-- | Type-level termination modes. Use 'L' for the logical mode and 'P' for
-- the programmatic mode.
module GHC.TerminationMode
  ( TerminationMode (..)
  , L
  , P
  ) where

-- | The logical and programmatic termination modes.
type data TerminationMode = Logical | Programmatic

-- | The logical mode.
type L = Logical

-- | The programmatic mode.
type P = Programmatic
