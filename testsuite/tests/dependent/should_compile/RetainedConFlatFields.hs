{-# LANGUAGE DependentTypes #-}
-- Source tables of a Char case and of a large elimination over constructors
-- with retained fields. A constructor whose field types do not mention a
-- retained field has flat field types, and the table works as for any
-- constructor. A constructor whose field types mention a retained field has
-- none: the function compiles, and its uses in types stay opaque.
-- A large elimination whose own argument is a retained constructor (big)
-- gets no table yet (an open limit); one under an ordinary constructor
-- (big2) does.
-- See Note [Retained constructor field telescopes] in GHC.Core.DataCon.
-- These used to panic in dataConInstOrigArgTys.
module RetainedConFlatFields where

import Data.Kind (Type)

data Nat = Z | S Nat

data Vec (n :: Nat) (a :: Type) where
  VNil :: Vec Z a
  VCons :: a -> Vec n a -> Vec (S n) a

-- Flat field types.
data R where
  MkR :: foreach (n :: Nat) -> Bool -> R

-- A field type mentions the retained field.
data D where
  MkD :: foreach (n :: Nat) -> Vec n Bool -> D

-- A Char case whose results are retained constructors.
fromChar :: Char -> R
fromChar c = case c of
  'a' -> MkR Z True
  'b' -> MkR (S Z) False
  _   -> MkR Z False

-- The same under an ordinary constructor.
fromCharMaybe :: Char -> Maybe R
fromCharMaybe c = case c of
  'a' -> Just (MkR Z True)
  _   -> Nothing

fromCharD :: Char -> D
fromCharD c = case c of
  'a' -> MkD Z VNil
  _   -> MkD (S Z) (VCons True VNil)

-- Large eliminations.
big :: R -> Type
big (MkR _ True) = Int
big (MkR _ False) = Bool

data Wrap = Wrap R | NoWrap

big2 :: Wrap -> Type
big2 (Wrap (MkR _ _)) = Int
big2 NoWrap = Bool

bigD :: D -> Type
bigD (MkD _ _) = Int

-- The large elimination with a nested retained constructor reduces.
x :: big2 ('Wrap (MkR Z True))
x = 5

y :: big2 'NoWrap
y = True
