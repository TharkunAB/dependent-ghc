{-# LANGUAGE DependentTypes #-}

-- Large eliminations over retained-constructor datatypes that have direct,
-- mutual, nested, indirect contravariant, or GADT negative recursion must
-- get no source table.
module RetainedLargeElimNegLib where

import Data.Kind (Type)

data Nat = Z | S Nat

-- 1. Direct negative recursion.
data DirectNeg where
  MkDN :: foreach (n :: Nat) -> (DirectNeg -> Nat) -> DirectNeg

bigDN :: DirectNeg -> Type
bigDN (MkDN _ _) = Int

-- 2. Mutual negative recursion (A mentions B -> Nat, B mentions A).
data MutA where
  MkMutA :: foreach (n :: Nat) -> (MutB -> Nat) -> MutA

data MutB = MkMutB MutA

bigMutA :: MutA -> Type
bigMutA (MkMutA _ _) = Int

-- 3. Reversed mutual negative recursion (A2 mentions B2, B2 mentions A2 -> Nat).
data MutA2 where
  MkMutA2 :: foreach (n :: Nat) -> MutB2 -> MutA2

data MutB2 = MkMutB2 (MutA2 -> Nat)

bigMutA2 :: MutA2 -> Type
bigMutA2 (MkMutA2 _ _) = Int

-- 4. Nested negative datatype.
data Loop = MkLoop (Loop -> Nat)

data NestNeg where
  MkNN :: foreach (n :: Nat) -> Loop -> NestNeg

bigNN :: NestNeg -> Type
bigNN (MkNN _ _) = Int

-- 5. Indirect contravariant mutual recursion through a non-mentioning wrapper.
data Contra a = MkContra (a -> Nat)

data Mid = MkMid (Contra Ind)

data Ind where
  MkInd :: foreach (n :: Nat) -> Mid -> Ind

bigInd :: Ind -> Type
bigInd (MkInd _ _) = Int

-- 6. Negative GADT field.
data NegGadt (n :: Nat) a where
  NGNil :: NegGadt Z a
  NGNeg :: (a -> Nat) -> NegGadt (S n) a

data BadG where
  MkBG :: foreach (n :: Nat) -> NegGadt n BadG -> BadG

bigBG :: BadG -> Type
bigBG (MkBG _ _) = Int
