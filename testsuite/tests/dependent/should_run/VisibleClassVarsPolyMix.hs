{-# LANGUAGE PolyKinds, RequiredTypeArguments, TypeApplications #-}
module Main (main) where

import VisibleClassVarsPolyMixProvider (PolyMix (..))

main :: IO ()
main = do
  print (pmix @Bool Int)
  print (pmix @Int Maybe)
