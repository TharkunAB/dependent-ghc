{-# LANGUAGE DependentTypes, SizedTypes, LogicalTypes, TypeApplications, GADTs #-}
module Main where

import Data.Type.Equality ((:~:)(Refl))
import GHC.Size
import SizedAndLogicalProvider

type S1 = SizeUp Size0
type S2 = SizeUp S1

sample :: SList (Fin S2) Bool
sample = SCons @(Fin S2) @S1 True (SCons @(Fin S1) @Size0 False SNil)

main :: IO ()
main = do
  let widened :: SList Infty Bool
      widened = widenList @S2 sample
  print (lengthS widened)
  let st :: Stream Infty Bool
      st = repeatInf (flipProof True)
  print (shead st, shead (tailInf st))
  case notNotL (notL False) of
    Refl -> print (flipProof (notL True))
