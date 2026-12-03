{-# LANGUAGE DependentTypes #-}
module LogicalRetainedEnumProvider (Colour(..), tag, forward) where

import Data.Proxy (Proxy(..))

data Colour = Red | Green

{-# NOINLINE tag #-}
tag :: foreach (c %L :: Colour) -> Proxy c
tag c = Proxy

forward :: foreach (c %L :: Colour) -> Proxy c
forward c = tag c
