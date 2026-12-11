{-# LANGUAGE DependentTypes #-}
module NativeIndexedClauseCoverage where

import Data.Kind (Type)
import Data.Type.Equality ((:~:)(Refl))

data Nat = Zero | Succ Nat
data Scope = Bounds Nat Nat

type Expr :: Scope -> Type
data Expr s where
  One :: Expr (Bounds d n)
  Two :: Expr (Bounds d n)
  Add :: Expr (Bounds d n) -> Expr (Bounds d n) -> Expr (Bounds d n)
  AtZero :: Expr (Bounds Zero n)

missing :: foreach (d :: Nat) (e :: Expr (Bounds (Succ d) Zero)) -> e :~: e
missing _ One = Refl
missing _ Two = Refl

trailing :: foreach (d :: Nat) (e :: Expr (Bounds (Succ d) Zero)) -> Bool -> e :~: e
trailing _ One flag = flag `seq` Refl
trailing _ Two _ = Refl

complete :: foreach (d :: Nat) (e :: Expr (Bounds (Succ d) Zero)) -> e :~: e
complete _ One = Refl
complete _ Two = Refl
complete _ (Add _ _) = Refl
