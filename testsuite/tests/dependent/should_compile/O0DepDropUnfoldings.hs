{-# LANGUAGE DependentTypes #-}
-- Regression test: -O0 with -fno-omit-interface-pragmas and
-- -fexpose-all-unfoldings must expose Core unfoldings for both ordinary and
-- retained DepFunTy bindings instead of dropping all unfoldings.
module O0DepDropUnfoldings (f, g) where

import Data.Type.Equality ((:~:) (..))

f :: Bool -> Bool
f True  = False
f False = True

g :: forall a. foreach (x :: a) -> x :~: x
g _ = Refl
