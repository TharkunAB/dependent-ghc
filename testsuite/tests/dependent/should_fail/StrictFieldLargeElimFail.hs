{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs, NoListTuplePuns #-}

-- The calls stay stuck. The term call evaluates the strict field.
module StrictFieldLargeElimFail where

import Data.Kind (Type)
import Data.Proxy (Proxy)
import Data.Type.Equality ((:~:) (Refl))

data Nat = Z | S Nat

data KR (n :: Nat) where
  KRZ :: !Bool -> KR Z
  KRS :: Bool -> KR (S Z)

kr :: forall (n :: Nat). KR n -> Type
kr (KRZ _) = Int
kr (KRS _) = Bool

data SB = MkSB !Bool | NoSB

sb :: SB -> Type
sb (MkSB b) = Proxy b
sb NoSB = Char

data SM = MkSM !(Maybe Bool)

sm :: SM -> Type
sm (MkSM _) = Int

-- The values of the field type cannot be listed, so the tables decline.
data SP a = MkSP !a

sp :: forall a. SP a -> Type
sp (MkSP _) = Int

data SI = MkSI !Int

si :: SI -> Type
si (MkSI _) = Int

rKR :: forall (b :: Bool). kr (KRZ b) :~: Int
rKR = Refl

rSB :: forall (b :: Bool). sb (MkSB b) :~: Proxy b
rSB = Refl

rSM :: forall (m :: Maybe Bool). sm (MkSM m) :~: Int
rSM = Refl

rSP :: forall (x :: Bool). sp (MkSP x) :~: Int
rSP = Refl

rSI :: forall (i :: Int). si (MkSI i) :~: Int
rSI = Refl
