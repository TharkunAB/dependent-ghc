-- Roadmap card existential-quantification: implicit opening of a qualified pair C /\ t (rule IGiven of the draft proposal #473).
-- Desired: this program compiles and runs.
-- GHC does not do this yet, so the test is marked as expected to fail.
{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
module Main where

import Data.Kind (Type)
import Data.Proxy (Proxy (Proxy))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Tuple (Unit)
import GHC.Types (List)
import GHC.Exists

mk :: Bool -> exists a. Show a /\ a
mk True = (1 :: Int)
mk False = "s"

showIt :: (exists a. Show a /\ a) -> String
showIt x = show x

main :: IO Unit
main = do
  putStrLn (showIt (mk True))
  putStrLn (show (mk False))
