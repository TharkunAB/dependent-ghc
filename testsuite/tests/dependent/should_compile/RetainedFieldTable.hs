{-# LANGUAGE AllowAmbiguousTypes, DependentTypes, NoListTuplePuns #-}

-- Another module reduces the tables of RetainedFieldTableLib.
module RetainedFieldTable where

import Data.Type.Equality ((:~:) (Refl))
import RetainedFieldTableLib

stepR :: forall (n :: Nat) (k :: Nat) (t :: R n). sizeR (RNode k t) :~: S (sizeR t)
stepR = Refl

pickZero :: forall (n :: Nat) (t :: R n). pickR (RNode Z t) :~: S Z
pickZero = Refl

pickSucc :: forall (n :: Nat) (k :: Nat) (t :: R n). pickR (RNode (S k) t) :~: plus k (pickR t)
pickSucc = Refl

sizeCon :: forall (n :: Nat) (k :: Nat) (as :: Args (arity k) n). sizeTm (Con k as) :~: S (sizeArgs as)
sizeCon = Refl

shiftCon :: forall (n :: Nat) (k :: Nat) (as :: Args (arity k) n). shiftTm (Con k as) :~: Con k (shiftArgs as)
shiftCon = Refl

isVarCon :: forall (n :: Nat) (k :: Nat) (as :: Args (arity k) n). isVar (Con k as) :~: False
isVarCon = Refl
