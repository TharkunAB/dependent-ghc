{-# LANGUAGE Trustworthy #-}

{-# LANGUAGE DataKinds #-}
{-# LANGUAGE ExplicitForAll #-}
{-# LANGUAGE ExplicitNamespaces #-}
{-# LANGUAGE MagicHash #-}
{-# LANGUAGE Modifiers #-}
{-# LANGUAGE NoImplicitPrelude #-}
{-# LANGUAGE PolyKinds #-}
{-# LANGUAGE RankNTypes #-}
{-# LANGUAGE RoleAnnotations #-}
{-# LANGUAGE SizedTypes #-}
{-# LANGUAGE StandaloneKindSignatures #-}
{-# LANGUAGE TypeApplications #-}
{-# LANGUAGE TypeFamilies #-}
{-# LANGUAGE TypeOperators #-}

{-# OPTIONS_HADDOCK print-explicit-runtime-reps #-}
{-# OPTIONS_GHC -Wno-unused-top-binds #-}

-----------------------------------------------------------------------------
-- |
-- Module      :  GHC.Internal.Size
-- License     :  see libraries/ghc-internal/LICENSE
--
-- Maintainer  :  ghc-devs@haskell.org
-- Stability   :  internal
-- Portability :  non-portable (GHC Extensions)
--
-- Wired-in sized-type primitives for @-XSizedTypes@.
--
-- All declarations in this module are wired into the compiler. This module
-- must contain no instances and no rewrite rules.
-- See Note [Wired-in sized type primitives] in GHC.Builtin.WiredIn.Size.
-----------------------------------------------------------------------------

module GHC.Internal.Size
  ( Size
  , Size0
  , SizeUp
  , SizeMax
  , type (<#)
  , type (<=#)
  , SizeSub#
  , coerceSize
  , coerceSize#
  , Delayed
  , delay
  , delay#
  , force
  , force#
  ) where

import GHC.Internal.Types

infix 4 <#, <=#

-- | Abstract kind of bounded ordinal sizes for @-XSizedTypes@.
data Size

-- | Zero size ordinal.
type Size0 :: Size
type family Size0

-- | Strict successor of a bounded ordinal size.
type SizeUp :: Size -> Size
type family SizeUp (i :: Size)

-- | Least upper bound of two bounded ordinal sizes.
type SizeMax :: Size -> Size -> Size
type family SizeMax (i :: Size) (j :: Size)

-- | Unboxed zero-bit strict size ordering constraint.
type (<#) :: Size -> Size -> CONSTRAINT ZeroBitRep
type family (i :: Size) <# (j :: Size)

-- | Unboxed zero-bit non-strict size ordering constraint.
type (<=#) :: Size -> Size -> CONSTRAINT ZeroBitRep
type family (i :: Size) <=# (j :: Size)

-- | Unboxed zero-bit directional size subtyping constraint.
type SizeSub# :: forall {r :: RuntimeRep}. TYPE r -> TYPE r -> CONSTRAINT ZeroBitRep
type family SizeSub# (a :: TYPE r) (b :: TYPE r)

-- | Abstract lifted call-by-need delayed computation indexed by a size bound.
-- The constructor @MkDelayed@ is private; GHC lowers 'delay#' and 'force#'
-- to updatable thunks wrapped in @MkDelayed@.
type Delayed :: Size -> (Size %'Unmatchable -> Type) -> Type
data Delayed i f = MkDelayed (Any @Type)
type role Delayed nominal nominal

-- | Primitive directional size cast lowered to the identity in @CoreToStg@.
coerceSize# :: forall {r :: RuntimeRep} (a :: TYPE r) (b :: TYPE r).
               SizeSub# a b => a -> b
coerceSize# = coerceSize#

-- | Directional size cast justified by a proven 'SizeSub#' constraint.
coerceSize :: forall {r :: RuntimeRep} (a :: TYPE r) (b :: TYPE r).
              SizeSub# a b => a -> b
coerceSize = coerceSize#

-- | Primitive constructor for a call-by-need 'Delayed' computation.
delay# :: forall (i :: Size) (f :: Size %'Unmatchable -> Type).
          (forall (j :: Size). (j <# i) => f j) -> Delayed i f
delay# = delay#

-- | Build a call-by-need 'Delayed' computation at size bound @i@.
delay :: forall (i :: Size) (f :: Size %'Unmatchable -> Type).
         (forall (j :: Size). (j <# i) => f j) -> Delayed i f
delay = delay#

-- | Primitive eliminator for a call-by-need 'Delayed' computation.
force# :: forall (i :: Size) (j :: Size) (f :: Size %'Unmatchable -> Type).
          (j <# i) => Delayed i f -> f j
force# = force#

-- | Force a 'Delayed' computation at a strictly smaller size @j <# i@.
force :: forall (i :: Size) (j :: Size) (f :: Size %'Unmatchable -> Type).
         (j <# i) => Delayed i f -> f j
force = force#
