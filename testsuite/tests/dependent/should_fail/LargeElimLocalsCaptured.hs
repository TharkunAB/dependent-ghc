{-# LANGUAGE DataKinds, DependentTypes, GADTs, ScopedTypeVariables #-}
module LargeElimLocalsCaptured where

import Data.Kind (Type)
import Data.Proxy (Proxy)
import Data.Type.Equality ((:~:)(Refl))

capturesTerm :: Bool -> Int
capturesTerm x = case (Refl :: result True :~: Int) of
  Refl -> 0
  where
    result :: Bool -> Type
    result True = if x then type Int else type Bool
    result False = Bool

capturesType :: forall (a :: Type). Proxy a -> Int
capturesType _ = case (Refl :: result True :~: Maybe a) of
  Refl -> 0
  where
    result :: Bool -> Type
    result True = Maybe a
    result False = Bool

rigid :: forall (b :: Bool). Proxy b -> Int
rigid _ = case (Refl :: result b :~: Int) of
  Refl -> 0
  where
    result :: Bool -> Type
    result True = Int
    result False = Bool
