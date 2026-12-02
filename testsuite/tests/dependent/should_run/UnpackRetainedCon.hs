{-# LANGUAGE DataKinds #-}
{-# LANGUAGE DependentTypes #-}
{-# LANGUAGE GADTs #-}
{-# LANGUAGE TypeOperators #-}
module Main where

import Data.Proxy (Proxy (..))
import UnpackRetainedConDefs

main :: IO ()
main = do
  let n2 = S (S Z)
      p  = MkPrefixUnpack 10 n2 Proxy
      s  = MkSuffixUnpack n2 () 20 (3, 4) Proxy
      a  = MkAutoStrictUnpack n2 30 Proxy
      nt = MkNewtypeUnpack n2 (Tag 40) Proxy
      ix :: IndexedUnpack n2
      ix = MkIndexedUnpack n2 () 50 (5, 6)
      tl = MkTeleUnpack n2 () 60 Proxy
      ec = MkExCtxUnpack n2 70 True
  print (evalPrefix p)
  print (evalSuffix s)
  print (evalAuto a)
  print (evalNewtype nt)
  print (evalIndexed ix)
  print (evalTele tl)
  putStrLn (evalExCtx ec)
  -- Pattern-match imported unpacked retained constructors directly in the client.
  case (p, s, ix, tl) of
    ( MkPrefixUnpack x1 n1 Proxy
      , MkSuffixUnpack _ () x2 (u, v) Proxy
      , MkIndexedUnpack _ () x3 (w, z)
      , MkTeleUnpack _ () x4 Proxy ) ->
        print (natToInt n1 + x1 + x2 + u + v + x3 + w + z + x4)
