{-# LANGUAGE GHC2024, DependentTypes, TemplateHaskell #-}
module DependentThReifyRetainedRecordFail where

import Data.Kind (Type)
import Language.Haskell.TH (reify)

data Nat = Z | S Nat

data Vec :: Nat -> Type -> Type where
  VNil  :: Vec Z a
  VCons :: a -> Vec n a -> Vec (S n) a

data Sized = MkSized
  { sLen :: Nat
  , sVec :: Vec sLen Int
  }

$(do
    _ <- reify ''Sized
    pure [])
