{-# LANGUAGE AllowAmbiguousTypes, DataKinds, DependentTypes, GADTs, NoListTuplePuns #-}

-- A catch-all row after a row that matches a constructor with a fixed
-- index. The certifier expands the catch-all row into one row per
-- constructor.
module IndexedLargeElimCatchAll where

import Data.Kind (Type)
import Data.Proxy (Proxy)
import Data.Type.Equality ((:~:) (Refl))

data Nat = Z | S Nat

data KA (n :: Nat) where
  KZ :: KA Z
  KS :: KA (S Z)

catchAll :: forall (n :: Nat). KA n -> Type
catchAll KZ = Int
catchAll _ = Bool

pCatch :: catchAll KS :~: Bool
pCatch = Refl

g :: forall (n :: Nat). KA n -> Type
g KZ = Int
g _ = Bool

pG0 :: g KZ :~: Int
pG0 = Refl

pG1 :: g KS :~: Bool
pG1 = Refl

-- The right-hand side uses the catch-all variable.
h :: forall (n :: Nat). KA n -> Type
h KZ = Int
h x = Proxy x

pH :: h KS :~: Proxy KS
pH = Refl

data V (n :: Nat) where
  VN :: V Z
  VC :: Bool -> V n -> V (S n)

-- A wildcard under a constructor.
f2 :: forall (n :: Nat). V n -> Type
f2 (VC _ VN) = Int
f2 (VC _ _) = Bool
f2 VN = Char

pF2 :: f2 (VC True (VC False VN)) :~: Bool
pF2 = Refl

pF3 :: f2 VN :~: Char
pF3 = Refl

-- A catch-all row above a sub-pattern with a fixed index.
data Box a = MkBox a

fy :: forall (n :: Nat). Box (KA n) -> Type
fy (MkBox KZ) = Int
fy _ = Bool

pFy :: fy (MkBox KS) :~: Bool
pFy = Refl

-- The first row survives the expansion of a later catch-all row.
pFy0 :: fy (MkBox KZ) :~: Int
pFy0 = Refl

-- A pattern signature names the index of a row. The row stays.
fs :: forall (n :: Nat). KA n -> Type
fs (KZ :: KA m) = Int
fs _ = Bool

pFs0 :: fs KZ :~: Int
pFs0 = Refl

pFs1 :: fs KS :~: Bool
pFs1 = Refl

fb :: forall (n :: Nat). Box (KA n) -> Type
fb (MkBox (KZ :: KA m)) = Int
fb _ = Bool

pFb :: fb (MkBox KZ) :~: Int
pFb = Refl

-- A pattern signature names an existential.
f3 :: forall (n :: Nat). V n -> Type
f3 (VC _ (VN :: V m)) = Int
f3 _ = Bool

pF3s :: f3 (VC True VN) :~: Int
pF3s = Refl
