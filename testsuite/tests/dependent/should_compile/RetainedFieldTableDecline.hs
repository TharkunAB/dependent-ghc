{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
-- Shapes that a source table does not support yet must compile without a
-- table and without a panic: a function-valued retained field and two retained
-- fields.
module RetainedFieldTableDecline where
data Nat = Z | S Nat
data F (n :: Nat) where
  FLeaf :: F n
  FNode :: foreach (g :: Nat -> Nat) -> F n -> F n
sizeF :: forall {n :: Nat}. F n -> Nat
sizeF FLeaf = Z
sizeF (FNode _ t) = S (sizeF t)
applyF :: forall {n :: Nat}. F n -> Nat
applyF FLeaf = Z
applyF (FNode g _) = g Z
data P (n :: Nat) where
  PLeaf :: P n
  PNode :: foreach (a :: Nat) -> foreach (b :: Nat) -> P n -> P n
sizeP :: forall {n :: Nat}. P n -> Nat
sizeP PLeaf = Z
sizeP (PNode _ _ t) = S (sizeP t)
data Q (n :: Nat) where
  QLeaf :: Q n
  QNode :: foreach (k :: Nat) -> Q n -> Q n
-- A default branch covers the retained constructor. This one has a table.
isLeafQ :: forall {n :: Nat}. Q n -> Bool
isLeafQ QLeaf = True
isLeafQ _ = False
