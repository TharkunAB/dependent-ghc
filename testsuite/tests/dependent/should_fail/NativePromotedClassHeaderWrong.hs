{-# LANGUAGE DependentTypes, FlexibleContexts #-}
module NativePromotedClassHeaderWrong where

import Data.Type.Equality ((:~:)(Refl))
import NativePromotedClassHeaderProvider

wrongInstance :: pick @Other @Key On :~: True
wrongInstance = Refl

wrongGiven :: forall a. Pick a Label => foreach (x :: a) -> pick @Label @a x :~: True
wrongGiven _ = Refl
