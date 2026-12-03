{-# LANGUAGE DataKinds, NoDependentTypes, TypeApplications #-}
module Main (main) where

import Control.Exception (ErrorCall, evaluate, try)
import Data.Type.Equality ((:~:)(Refl))
import SystemDECheckedReflectProvider (Nat(..), Vec(..), first, fromMatch, step)

reflectEq :: Bool -> Bool
reflectEq = not

main :: IO ()
main = do
  let xs = (42 :: Int) :> VNil
  demand <- try (evaluate (first (fromMatch @('S 'Z) (error "outer witness") xs)))
  print (first (step @'Z xs), reflectEq True, first (fromMatch @('S 'Z) Refl xs), isError demand)
  where
    isError :: Either ErrorCall Int -> Bool
    isError (Left _) = True
    isError (Right _) = False
