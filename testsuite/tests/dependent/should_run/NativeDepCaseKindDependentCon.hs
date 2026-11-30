{-# LANGUAGE DependentTypes #-}
-- A dependent case on a retained constructor field n, with a type binder t
-- after the field whose kind mentions n. Needs the change that accepts
-- existential type binders after retained fields (C1.2), and the dependent-case
-- fix for kind-dependent variables. The constructions use Z and a variable
-- index, so they do not need the CorePrep cast for constructed indices.
module Main where

data Nat = Z | S Nat

data Tag (n :: Nat) = MkTag

data Q (n :: Nat) (t :: Tag n) = MkQ Int

data Ix where
  MkIx :: foreach (n :: Nat) -> forall (t :: Tag n). Q n t -> Ix

describe :: Ix -> Int
describe (MkIx n @t q) = case n of
  Z   -> case (q :: Q Z t) of MkQ k -> k
  S _ -> case (q :: Q n t) of MkQ k -> 10 * k
{-# NOINLINE describe #-}

wrap :: foreach (m :: Nat) -> Int -> Ix
wrap m k = MkIx m @MkTag (MkQ k)
{-# NOINLINE wrap #-}

main :: IO ()
main = do
  print (describe (MkIx Z @MkTag (MkQ 1)))
  print (describe (wrap (S Z) 2))
