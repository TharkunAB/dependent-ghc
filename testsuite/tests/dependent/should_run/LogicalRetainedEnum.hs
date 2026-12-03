{-# LANGUAGE DataKinds #-}
module Main where

import Data.Proxy (Proxy(..))
import LogicalRetainedEnumProvider

main :: IO ()
main = print (tag Red :: Proxy 'Red, forward Green :: Proxy 'Green)
