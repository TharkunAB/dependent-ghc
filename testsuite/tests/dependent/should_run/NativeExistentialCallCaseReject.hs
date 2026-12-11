{-# LANGUAGE DependentTypes #-}
module NativeExistentialCallCaseReject where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))
import NativeExistentialCallCaseProv (Nat(..), Choice(..), Package(..), seal (..), advance (..))

callWithArrowResult
  :: forall {xs} (x :: Nat). foreach (c :: Choice xs) -> () ->
     seal (Next c :: Choice (x : xs)) :~: advance ('Proxy :: Proxy x) (seal c)
callWithArrowResult c = case seal c of
  Box _ _ -> \() -> Refl
