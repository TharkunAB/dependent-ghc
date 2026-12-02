{-# LANGUAGE DataKinds, DependentTypes #-}
module WithheldBodyCallbackFail where

import Data.Type.Equality ((:~:)(Refl))
import WithheldBodyCallbackFailDef (secret, apply (..))

-- Passing a withheld function as a callback must not unfold its body.
bad :: apply WithheldBodyCallbackFailDef.secret True :~: True
bad = Refl
