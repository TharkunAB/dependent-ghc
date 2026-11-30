{-# LANGUAGE DependentTypes #-}
-- A required type variable bound after a retained field cannot occur in
-- the result type.
module RetainedFieldReqForallFail where

import Data.Kind (Type)

data Nat = Z | S Nat

data T (a :: Type) where
  MkT :: foreach (n :: Nat) -> forall b -> b -> T b
