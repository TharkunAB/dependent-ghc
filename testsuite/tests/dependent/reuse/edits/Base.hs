{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module Base where

data Nat = Z | S Nat

plus :: Nat -> Nat -> Nat
plus Z     m = m
plus (S n) m = S (plus n m)
