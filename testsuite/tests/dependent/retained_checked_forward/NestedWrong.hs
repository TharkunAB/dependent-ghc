{-# LANGUAGE DependentTypes #-}
module NestedWrong where

import NestedCaller (computed (..), ordered (..))
import Data.Type.Equality ((:~:) (Refl))
import NestedProvider (Ix, produce (..), producePair (..), seed (..))

wrongPayload :: foreach (b :: Bool) -> foreach (x :: Ix b) -> computed b x :~: produce @b (seed @b x)
wrongPayload _ _ = Refl

wrongOrder :: foreach (b :: Bool) -> foreach (x :: Ix b) -> foreach (y :: Ix b)
           -> ordered b x y :~: producePair @b (seed @b y) (seed @b x)
wrongOrder _ _ _ = Refl
