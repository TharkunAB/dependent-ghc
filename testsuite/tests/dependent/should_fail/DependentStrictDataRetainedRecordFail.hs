{-# LANGUAGE GHC2024, DependentTypes, StrictData, LazyFieldAnnotations #-}
module DependentStrictDataRetainedRecordFail where

import Data.Kind (Type)

data Nat = Z | S ~Nat

data Vec :: Nat -> Type -> Type where
  VNil  :: Vec Z a
  VCons :: ~a -> ~(Vec n a) -> Vec (S n) a

-- StrictData prevents recognition of dependent records (GHC-45510).
data Sized = MkSized
  { sLen :: ~Nat
  , sVec :: ~(Vec sLen Int)
  }

-- StrictData also prevents promotion of retained constructors even with ~ fields (GHC-83605).
data Box where
  MkBox :: foreach (n :: Nat) -> ~(Vec n Int) -> Box

type PromBox = 'MkBox Z 'VNil :: Box
