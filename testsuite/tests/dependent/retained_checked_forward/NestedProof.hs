{-# LANGUAGE DependentTypes #-}
module NestedProof where

import NestedCaller (computed (..), known (..), ordered (..))
import Data.Type.Equality ((:~:) (Refl))
import NestedProvider (Ix, invert (..), produce (..), producePair (..), seed (..))

knownProof :: foreach (b :: Bool) -> foreach (x :: Ix b) -> known b x :~: produce @b (seed @b x)
knownProof _ _ = Refl

computedProof :: foreach (b :: Bool) -> foreach (x :: Ix b) -> computed b x :~: produce @b (seed @b (invert @b x))
computedProof _ _ = Refl

orderProof :: foreach (b :: Bool) -> foreach (x :: Ix b) -> foreach (y :: Ix b)
           -> ordered b x y :~: producePair @b (seed @b x) (seed @b y)
orderProof _ _ _ = Refl
