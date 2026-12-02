{-# LANGUAGE DataKinds #-}
{-# LANGUAGE DependentTypes #-}
{-# LANGUAGE GADTs #-}
{-# LANGUAGE RecordWildCards #-}
-- Regression test: strict/unpacked dependent record cases must not fall
-- through to tcIndexedCaseMatches on wildcard/RecordWildCards matches, and
-- SimpleOpt/PMC must treat strict retained record Ids consistently.
module StrictRetainedRecordCaseFallback where

import Data.Kind (Type)

data Nat = Z | S Nat

data Vec :: Nat -> Type -> Type where
  VNil :: Vec Z a
  (:>) :: a -> Vec n a -> Vec (S n) a
infixr 5 :>

vlen :: Vec n a -> Int
vlen VNil      = 0
vlen (_ :> xs) = 1 + vlen xs

data Box = MkBox
  { blen   :: Nat
  , bvec   :: Vec blen Char
  , bcount :: {-# UNPACK #-} !Int
  }

-- Wildcard case fallback on a strict retained record.
wildCase :: foreach (b :: Box) -> Vec (blen b) Char -> Int
wildCase b w = case b of
  _ -> vlen w

-- RecordWildCards match on a strict retained record.
wildCardsCase :: Box -> Int
wildCardsCase b = case b of
  MkBox {..} -> vlen bvec + bcount

-- Trivial variable copy of a strict retained record (SimpleOpt).
copyBox :: foreach (b :: Box) -> Vec (blen b) Char -> Int
copyBox b w =
  let b2 = b
  in case b2 of
       MkBox _ v c -> vlen v + vlen w + c
