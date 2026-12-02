{-# LANGUAGE DependentTypes, TypeFamilies #-}
module NativeRetainedFamilyProvider where

data family Envelope a
data instance Envelope Bool where
  Wrap :: foreach (b :: Bool) -> Envelope Bool

hold :: Bool -> Envelope Bool
hold b = Wrap b
{-# NOINLINE hold #-}
