{-# LANGUAGE DependentTypes, GADTs, ObservationalTypes, PolyKinds, RankNTypes, TypeOperators #-}
-- | Exploratory target examples for the OTT / XTT spike.
-- See docs/dependent-haskell/specs/ott-xtt-spike.md.
--
-- This module illustrates the target surface programs that -XObservationalTypes
-- is designed to support once solver boundary checking, coe/castObs reduction,
-- Core Lint interval checks, and totality/seq-freedom gating are implemented.
-- It is not yet wired into all.T as an active passing test.
module XttIntervalSpike where

import Data.Kind (Type)
import Data.Type.Equality ((:~:)(Refl))

-- Surface placeholder for a homogeneous path type over the zero-bit interval.
-- Under full XTT support, Path a x y elaborates to PathP# (\_ -> a) x y.
type Path (a :: Type) (x :: a) (y :: a) = x :~: y

-- Target 1: Congruence (in XTT: cong f p = \i -> f (p i)).
congTarget :: forall a b (x :: a) (y :: a) (f :: a -> b).
              Path a x y -> Path b (f x) (f y)
congTarget Refl = Refl

-- Target 2: Function extensionality (in XTT: funExt p = \i x -> p x i).
-- Requires totality and seq-freedom gating on f and g; see Section 3 of
-- docs/dependent-haskell/specs/ott-xtt-spike.md.
type FunExtTarget (a :: Type) (b :: Type) (f :: a -> b) (g :: a -> b)
  = (forall (x :: a). Path b (f x) (g x)) -> Path (a -> b) f g

-- Target 3: Observational isomorphism record (UIP-compatible, zero-bit proofs).
data ObsIso (a :: Type) (b :: Type) where
  MkObsIso :: forall a b (to :: a -> b) (from :: b -> a).
              (forall (x :: a). Path a (from (to x)) x)
           -> (forall (y :: b). Path b (to (from y)) y)
           -> ObsIso a b
