{-# LANGUAGE DataKinds #-}
module Main where

import Data.Proxy (Proxy(..))
import LogicalRetainedEnumProvider

main :: IO ()
main = do
  print (tag Red :: Proxy 'Red, forward Green :: Proxy 'Green)
  print (tagNat (Succ Zero) :: Proxy ('Succ 'Zero),
         forwardSucc (Succ Zero) :: Proxy ('Succ ('Succ 'Zero)))
