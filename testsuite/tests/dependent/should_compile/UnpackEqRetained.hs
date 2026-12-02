{-# LANGUAGE DependentTypes #-}
{-# OPTIONS_GHC -Wno-unusable-unpack-pragmas #-}
-- Regression test: strict or UNPACK equality-bearing fields (such as (:~:),
-- Coercion, or a newtype wrapping (:~:)) in a retained constructor must stay
-- boxed so -funbox-small-strict-fields does not introduce CoVar fields into
-- ordinary unpacked slots and fail Core Lint at -O1/-O2.
module UnpackEqRetained where

import Data.Proxy (Proxy (Proxy))
import Data.Type.Coercion (Coercion (Coercion))
import Data.Type.Equality ((:~:) (Refl))

data Nat = Z | S Nat

newtype EqWrap a b = EqWrap (a :~: b)

data Foo a b where
  MkFoo :: foreach (n :: Nat) -> !(a :~: b) -> Proxy n -> Foo a b

data FooExplicit a b where
  MkFooExplicit :: foreach (n :: Nat) -> {-# UNPACK #-} !(a :~: b) -> Proxy n -> FooExplicit a b

data Bar a b where
  MkBar :: foreach (n :: Nat) -> !(Coercion a b) -> Proxy n -> Bar a b

data Baz a b where
  MkBaz :: foreach (n :: Nat) -> !(EqWrap a b) -> Proxy n -> Baz a b

f :: Foo a b -> Int
f (MkFoo Z Refl Proxy)     = 0
f (MkFoo (S _) Refl Proxy) = 1

fExplicit :: FooExplicit a b -> Int
fExplicit (MkFooExplicit Z Refl Proxy)     = 0
fExplicit (MkFooExplicit (S _) Refl Proxy) = 1

g :: Bar a b -> Int
g (MkBar Z Coercion Proxy)     = 0
g (MkBar (S _) Coercion Proxy) = 1

h :: Baz a b -> Int
h (MkBaz Z (EqWrap Refl) Proxy)     = 0
h (MkBaz (S _) (EqWrap Refl) Proxy) = 1
