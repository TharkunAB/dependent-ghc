{-# LANGUAGE DependentTypes #-}
-- A matchable function is accepted at an unmatchable field of a promoted
-- data constructor.
-- See Note [Matchability forgetfulness in visible type applications]
-- in GHC.Tc.Gen.HsType.
module PromotedConFieldForget where

import Data.Type.Equality ((:~:) (..))

data Nat = Z | S Nat

data F (n :: Nat) where
  FLeaf :: F n
  FNode :: foreach (g :: Nat -> Nat) -> F n -> F n

applyF :: forall {n :: Nat}. F n -> Nat
applyF FLeaf = Z
applyF (FNode g _) = g Z

-- | A promoted data constructor in a retained field.
viaCon :: applyF (FNode S (FLeaf @Z)) :~: S Z
viaCon = Refl
