{-# LANGUAGE DependentTypes #-}
-- A required forall after a retained field is not supported yet.
module RetainedFieldReqForallFail where

data Nat = Z | S Nat

data T where
  MkT :: foreach (n :: Nat) -> forall b -> b -> T
