{-# LANGUAGE DataKinds, DependentTypes, ScopedTypeVariables, TypeApplications #-}
module SystemDEErasedLogicalProvider
  (Colour(..), checked, forward, Nat(..), checkedNat, successor, checkedAfter, checkedAfterTwo) where

import Data.Proxy (Proxy(..))
import GHC.TerminationMode (L)

data Colour = Red | Green

checked :: forall (c %L :: Colour). Proxy c
checked = Proxy

forward :: forall (c %L :: Colour). Proxy c
forward = checked @c

data Nat = Zero | Succ Nat

checkedNat :: forall (n %L :: Nat). Proxy n
checkedNat = Proxy

successor :: forall (n %L :: Nat). Proxy ('Succ n)
successor = checkedNat @('Succ n)

checkedAfter :: Bool -> (forall (n %L :: Nat). (Proxy n, Bool))
checkedAfter value = (Proxy, value)

checkedAfterTwo :: Bool -> (Char -> (forall (index %L :: Nat). (Proxy index, (Bool, Char))))
checkedAfterTwo value tag = (Proxy, (value, tag))
