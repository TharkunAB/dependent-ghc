{-# LANGUAGE DataKinds, DependentTypes #-}
module HandWrittenEqNoFabricateFail where

import Data.Type.Equality ((:~:)(Refl))

data Unit = MkUnit

-- Hand-written Eq returns False at runtime; compiler must not fabricate True.
instance Eq Unit where
  _ == _ = (0 :: Int) == (1 :: Int)

bad :: (MkUnit == MkUnit) :~: True
bad = Refl
