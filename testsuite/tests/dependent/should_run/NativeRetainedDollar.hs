{-# LANGUAGE DataKinds, DependentTypes, GADTs, RankNTypes #-}
{-# LANGUAGE TypeAbstractions, TypeApplications #-}
module Main where

import Data.Proxy (Proxy (..))
import NativeRetainedDollarLib

result :: Retained P
result = construct $ \ @a b _ _ -> case b of
  True -> Proxy
  False -> error "wrong retained callback input"

main :: IO ()
main = case result of
  MkRetained True check -> case check @Bool True Proxy Proxy of
    Proxy -> print True
  MkRetained False _ -> print False
