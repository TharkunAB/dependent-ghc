{-# LANGUAGE AllowAmbiguousTypes, DependentTypes, TypeFamilies #-}

module TotalityOccurs where

import Data.Kind (Type)
import Data.Type.Equality ((:~:) (Refl))
import GHC.Matchability (M, U, Matchability)

type IdU (x :: Type) = x
type ConstBool (x :: Bool) = Bool
type Ignore (x :: Type) = Maybe

type family Select (tag :: Bool) :: Type %U -> Type where
  Select True = IdU

type family MatchableResult (tag :: Bool) :: Type %M -> Type where
  MatchableResult True = Maybe

type family MixedResult (tag :: Bool) :: Type %U -> Type %M -> Type where
  MixedResult True = Ignore

data Holder (b :: Bool)

type family Domain (a :: Type) :: Type where
  Domain (Holder True) = Bool

{-# TOTAL matchable #-}
matchable :: forall (f :: Type %M -> Type) a. f a :~: a -> Bool
matchable p = case p of {}

{-# TOTAL matchableResult #-}
matchableResult :: forall (tag :: Bool) a. MatchableResult tag a :~: a -> Bool
matchableResult p = case p of {}

{-# TOTAL matchableKind #-}
matchableKind :: forall (a :: Type) (f :: a %M -> Type) (x :: a). f x :~: a -> Bool
matchableKind p = case p of {}

-- A rigid occurrence survives beside a potentially soluble one.
{-# TOTAL mixed #-}
mixed :: forall (f :: Type %U -> Type) a. (f a, a) :~: a -> Bool
mixed p = case p of {}

{-# TOTAL mixedSpine #-}
mixedSpine :: forall (tag :: Bool) a. MixedResult tag a a :~: a -> Bool
mixedSpine p = case p of {}

{-# TOTAL mixedKind #-}
mixedKind :: forall a (f :: (Domain a, a) %M -> Type) (x :: (Domain a, a)).
  f x :~: a -> Bool
mixedKind p = case p of {}

{-# TOTAL unmatchable #-}
unmatchable :: forall (f :: Type %U -> Type) a. f a :~: a -> Bool
unmatchable Refl = True

{-# TOTAL unknownMatchability #-}
unknownMatchability :: forall (m :: Matchability) (f :: Type %m -> Type) a.
  f a :~: a -> Bool
unknownMatchability Refl = True

{-# TOTAL familyResult #-}
familyResult :: forall (tag :: Bool) a. Select tag a :~: a -> Bool
familyResult Refl = True

{-# TOTAL kindOnly #-}
kindOnly :: forall (a :: Type) (f :: a %U -> Type) (x :: a). f x :~: a -> Bool
kindOnly Refl = True

{-# TOTAL matchableKindFamily #-}
matchableKindFamily :: forall a (f :: Domain a %M -> Type) (x :: Domain a).
  f x :~: a -> Bool
matchableKindFamily Refl = True

inhabited :: (Bool, Bool, Bool, Bool, Bool)
inhabited =
  ( unmatchable @IdU @Bool Refl
  , unknownMatchability @U @IdU @Bool Refl
  , familyResult @True @Bool Refl
  , kindOnly @Bool @ConstBool @True Refl
  , matchableKindFamily @(Holder True) @Holder @True Refl
  )
