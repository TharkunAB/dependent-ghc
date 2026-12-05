{-# LANGUAGE DependentTypes, NoListTuplePuns #-}

-- A function that matches on a constructor with a retained (foreach) field
-- gets a source table. A later field type can mention the retained field.
module RetainedFieldTableLib
  ( Nat (..), plus (..), arity (..)
  , R (..), sizeR (..), pickR (..)
  , Args (..), Tm (..), isVar (..), sizeTm (..), sizeArgs (..), shiftTm (..), shiftArgs (..)
  ) where

data Nat = Z | S Nat

plus :: Nat -> Nat -> Nat
plus Z n = n
plus (S m) n = S (plus m n)

arity :: Nat -> Nat
arity Z = Z
arity (S k) = S (S k)

-- No later field mentions the retained field.
data R (n :: Nat) where
  RLeaf :: R n
  RNode :: foreach (k :: Nat) -> R n -> R n

sizeR :: forall {n :: Nat}. R n -> Nat
sizeR RLeaf = Z
sizeR (RNode _ t) = S (sizeR t)

-- An equation can match a constructor on the retained field itself.
pickR :: forall {n :: Nat}. R n -> Nat
pickR RLeaf = Z
pickR (RNode Z _) = S Z
pickR (RNode (S k) t) = plus k (pickR t)

-- The type of the second field mentions the retained field.
data Args (m :: Nat) (n :: Nat) where
  ANil  :: Args Z n
  ACons :: Tm n -> Args m n -> Args (S m) n

data Tm (n :: Nat) where
  Var :: Nat -> Tm n
  Con :: foreach (k :: Nat) -> Args (arity k) n -> Tm n

isVar :: forall {n :: Nat}. Tm n -> Bool
isVar (Var _) = True
isVar _ = False

sizeTm :: forall {n :: Nat}. Tm n -> Nat
sizeTm (Var _) = S Z
sizeTm (Con _ as) = S (sizeArgs as)

sizeArgs :: forall {m :: Nat} {n :: Nat}. Args m n -> Nat
sizeArgs ANil = Z
sizeArgs (ACons t as) = plus (sizeTm t) (sizeArgs as)

shiftTm :: forall {n :: Nat}. Tm n -> Tm (S n)
shiftTm (Var x) = Var (S x)
shiftTm (Con k as) = Con k (shiftArgs as)

shiftArgs :: forall {m :: Nat} {n :: Nat}. Args m n -> Args m (S n)
shiftArgs ANil = ANil
shiftArgs (ACons t as) = ACons (shiftTm t) (shiftArgs as)
