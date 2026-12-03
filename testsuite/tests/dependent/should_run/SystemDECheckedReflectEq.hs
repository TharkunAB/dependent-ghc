{-# LANGUAGE DataKinds, NoDependentTypes, TypeApplications #-}
module Main (main) where

import SystemDECheckedReflectProvider (Nat(..), Vec(..), first, step)

reflectEq :: Bool -> Bool
reflectEq = not

main :: IO ()
main = print (first (step @'Z ((42 :: Int) :> VNil)), reflectEq True)
