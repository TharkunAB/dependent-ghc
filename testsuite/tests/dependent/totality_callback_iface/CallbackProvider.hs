{-# LANGUAGE DependentTypes, NoListTuplePuns #-}

module CallbackProvider (scanFields, scanRefed) where

import GHC.List (List)

-- The callback result carries a, so the callback can supply another input of
-- its own domain. The implementation only calls it on fields it matched.
{-# NOINLINE scanFields #-}
scanFields :: forall a. (foreach (v :: a) -> Maybe a)
           -> foreach (skip :: Bool) (fields :: List a) -> Maybe a
scanFields _ _ [] = Nothing
scanFields obs True  (_ : xs) = scanFields obs False xs
scanFields obs False (x : xs) = case obs x of
  Nothing -> scanFields obs False xs
  Just y  -> Just y

-- Same public type and relative totality as the good provider. The result of
-- an observer can supply a value unrelated to the fields being scanned.
{-# NOINLINE scanRefed #-}
scanRefed :: forall a. (foreach (v :: a) -> Maybe a)
           -> foreach (skip :: Bool) (fields :: List a) -> Maybe a
scanRefed _ _ [] = Nothing
scanRefed obs True  (_ : xs) = scanRefed obs False xs
scanRefed obs False (x : xs) = case obs x of
  Nothing -> scanRefed obs False xs
  Just y  -> obs y
