{-# LANGUAGE DataKinds, NoDependentTypes, TypeApplications #-}
module Main (main) where

import Control.Exception (ErrorCall, evaluate, try)
import Data.Type.Equality ((:~:)(Refl))
import SystemDECheckedReflectProvider (Nat(..), Vec(..), first, fromMatch, step, composed)

reflectEq :: Bool -> Bool
reflectEq = not

main :: IO ()
main = do
  let xs = (42 :: Int) :> VNil
  demand <- try (evaluate (first (fromMatch @('S 'Z) (error "outer witness") xs)))
  print (first (step @'Z xs), reflectEq True, first (fromMatch @('S 'Z) Refl xs), isError demand)
  firstWitness <- try (evaluate (composed (error "first witness" :: Int :~: Int) Refl (41 :: Int)))
  secondWitness <- try (evaluate (composed Refl (error "second witness" :: Int :~: Int) (41 :: Int)))
  print (composed Refl Refl (41 :: Int), isError firstWitness, isError secondWitness)
  where
    isError :: Either ErrorCall Int -> Bool
    isError (Left _) = True
    isError (Right _) = False
