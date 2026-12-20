{-# LANGUAGE CPP, DependentTypes, NoListTuplePuns #-}
module P (partial, first, second) where

import Base

-- The Core has the position of this function, for the message of a failed match.
partial :: Nat -> Nat
partial (S n) = n

-- The Core of this function has no position.
first :: Nat -> Nat
first n = S n

second :: Nat -> Nat
#if defined(EDIT)
second n = S (S n)
#else
second n = S n
#endif
