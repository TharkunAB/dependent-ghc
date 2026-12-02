{-# LANGUAGE DependentTypes #-}
module EvalPluginCase where

import EvalPluginFamilies

type Selected (b :: Bool) = case ExternalIdentity b of
  True -> Bool
  False -> Int

flag :: Selected True
flag = True

count :: Selected False
count = (7 :: Int)
