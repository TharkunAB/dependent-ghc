{-# LANGUAGE DataKinds, DependentTypes, ExplicitNamespaces, GADTs, RankNTypes, TypeApplications #-}

module TotalityPolyFieldSubterm where

import Data.Kind (Type)
import Prelude (Maybe (..))

data N = Z | S N

{-# TOTAL add #-}
add :: N -> N -> N
add Z y     = y
add (S x) y = S (add x y)

data Tree (w :: N) where
  Leaf :: Tree w
  Node :: (forall a. Tree a) -> Tree w

data VisTree (w :: N) where
  VLeaf :: VisTree w
  VNode :: (forall (a :: N) -> VisTree a) -> VisTree w

data PlainTree where
  PLeaf :: PlainTree
  PNode :: (forall (a :: Type). PlainTree) -> PlainTree

data Outer where
  OLeaf :: Outer
  ONode :: (N -> Inner) -> Outer

data Inner where
  ILeaf :: Inner
  INode :: (forall (a :: N). Outer) -> Inner

-- Direct erased type application on a polymorphic subtree field.
{-# TOTAL size #-}
size :: Tree w -> N
size Leaf     = Z
size (Node k) = S (size (k @Z))

-- Instantiation at the caller's own type variable.
{-# TOTAL sizeAt #-}
sizeAt :: forall (w :: N). Tree w -> N
sizeAt Leaf     = Z
sizeAt (Node k) = S (sizeAt (k @w))

-- Nested pattern match scrutinizing k @Z directly.
{-# TOTAL deepSize #-}
deepSize :: Tree w -> N
deepSize Leaf     = Z
deepSize (Node k) = case k @Z of
  Leaf    -> S Z
  Node k2 -> S (S (deepSize (k2 @Z)))

-- Shared let-bound alias of k @Z.
{-# TOTAL letSize #-}
letSize :: Tree w -> N
letSize Leaf     = Z
letSize (Node k) =
  let y = k @Z
  in S (add (letSize y) (letSize y))

-- Size summary through a helper returning k @Z.
{-# TOTAL unwrap #-}
unwrap :: Tree w -> Maybe (Tree Z)
unwrap Leaf     = Nothing
unwrap (Node k) = Just (k @Z)

{-# TOTAL viaUnwrap #-}
viaUnwrap :: Tree w -> N
viaUnwrap t = case unwrap t of
  Nothing -> Z
  Just u  -> S (viaUnwrap u)

-- Visible erased forall quantifier.
{-# TOTAL visSize #-}
visSize :: VisTree w -> N
visSize VLeaf     = Z
visSize (VNode k) = S (visSize (k Z))

-- Unindexed datatype with a polymorphic field.
{-# TOTAL plainSize #-}
plainSize :: PlainTree -> N
plainSize PLeaf     = Z
plainSize (PNode k) = S (plainSize (k @N))

-- Polymorphic first-order field projected from a higher-order subterm value.
{-# TOTAL outerSize #-}
outerSize :: Outer -> N
outerSize OLeaf     = Z
outerSize (ONode f) = case f Z of
  ILeaf   -> S Z
  INode k -> S (S (outerSize (k @Z)))
