{-# LANGUAGE DataKinds, DependentTypes, GADTs, KindSignatures #-}
module DependentRecordMultiWitnessDeclFail where

import Data.Kind (Type)
import Data.Proxy (Proxy (..))

data Nat = Z | S Nat

data Vec (n :: Nat) (a :: Type) where
  VNil  :: Vec Z a
  VCons :: a -> Vec n a -> Vec (S n) a

data Grid (r :: Nat) (c :: Nat) where
  GNil  :: Grid Z c
  GCons :: Vec c Int -> Grid r c -> Grid (S r) c

-- 1. Missing witness in second constructor.
data BadMissing
  = BM1 { bmTag :: Bool, bmLen :: Nat, bmVec :: Vec bmLen Int }
  | BM2 { bmTag :: Bool, bmOther :: Int }

-- 2. Disjoint witnesses across constructors.
data BadDisjoint
  = BD1 { bdA :: Nat, bdVA :: Vec bdA Int }
  | BD2 { bdB :: Nat, bdVB :: Vec bdB Int }

-- 3. Chained witness depending on an earlier witness.
data BadChain = MkBadChain
  { chN :: Nat
  , chV :: Vec chN Int
  , chP :: Proxy chV
  }

-- 4. Strict multi-constructor where second constructor does not use second witness as witness.
data BadStrictPartial
  = BSP1 { bspR :: Nat, bspC :: Nat, bspG :: !(Grid bspR bspC) }
  | BSP2 { bspR :: Nat, bspC :: Nat, bspV :: !(Vec bspR Int) }
