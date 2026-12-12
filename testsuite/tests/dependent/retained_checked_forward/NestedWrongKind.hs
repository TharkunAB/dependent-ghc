{-# LANGUAGE DependentTypes #-}
module NestedWrongKind where

import NestedCaller (computed (..))
import Data.Type.Equality ((:~:) (Refl))
import NestedProvider (Ix, invert (..), produce (..), seed (..))

wrongDomain :: foreach (b :: Bool) -> foreach (x :: Ix b) -> computed b x :~: produce @b (seed @True (invert @b x))
wrongDomain _ _ = Refl
