{-# LANGUAGE DependentTypes, TypeFamilies #-}
module NativeRetainedFamilyProvider where

import Data.Kind (Type)
import Data.Proxy (Proxy)

data family Envelope a
data instance Envelope Bool where
  Wrap :: foreach (b :: Bool) -> Envelope Bool

hold :: Bool -> Envelope Bool
hold b = Wrap b
{-# NOINLINE hold #-}

data family Parcel a
data instance Parcel Bool where
  Early :: forall (a :: Type). foreach (b :: Bool) -> Proxy a -> Parcel Bool
  Late :: foreach (b :: Bool) -> forall (a :: Type). Proxy a -> Parcel Bool
  Required :: foreach (b :: Bool) -> forall (a :: Type) -> Proxy a -> Parcel Bool

data family Evidence (n :: Bool)
data instance Evidence n where
  Equal :: foreach (b :: Bool) -> (n ~ b) => Evidence n
