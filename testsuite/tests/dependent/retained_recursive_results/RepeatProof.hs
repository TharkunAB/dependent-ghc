{-# LANGUAGE DependentTypes #-}
module RepeatProof where

import Data.Type.Equality ((:~:) (Refl))
import RepeatProvider (N (..), Vec (..), repeatVec (..))

zero :: foreach (x :: Bool) -> repeatVec Z x :~: VNil
zero _ = Refl

step :: foreach (tag :: N) -> foreach (child :: N) -> foreach (x :: Bool) ->
        repeatVec (S tag child) x :~: VCons tag x (repeatVec child x)
step _ _ _ = Refl
