{-# LANGUAGE GADTs #-}
{-# LANGUAGE PolyKinds #-}
{-# LANGUAGE RankNTypes #-}
{-# LANGUAGE Safe #-}
{-# LANGUAGE TypeOperators #-}

-- | Termination modes and checked equality reflection. Use 'L' for the
-- logical mode and 'P' for the programmatic mode.
module GHC.TerminationMode
  ( TerminationMode (..)
  , L
  , P
  , reflectEq
  ) where

import GHC.Internal.Data.Type.Equality ((:~:)(Refl))
import GHC.Internal.Types (TerminationMode(..))

-- | The logical mode.
type L = Logical

-- | The programmatic mode.
type P = Programmatic

-- | Use a checked proof of nominal equality in the body.
-- Enable @LogicalEquality@ and supply both arguments. Write the witness as an
-- explicitly typed @Refl@ or compose such witnesses with @sym@, @trans@ or @apply@
-- from @Data.Type.Equality@. The compiler checks the witness before it
-- checks the body under the equality. The checked call uses a nominal
-- coercion and has no runtime witness.
reflectEq :: forall {k} (a :: k) (b :: k) r. (a :~: b) -> ((a ~ b) => r) -> r
reflectEq Refl body = body
