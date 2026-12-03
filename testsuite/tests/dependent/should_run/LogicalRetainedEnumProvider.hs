{-# LANGUAGE DependentTypes #-}
module LogicalRetainedEnumProvider (Colour(..), tag, forward, Nat(..), tagNat, forwardSucc) where

import Data.Proxy (Proxy(..))

data Colour = Red | Green

{-# NOINLINE tag #-}
tag :: foreach (c %L :: Colour) -> Proxy c
tag c = Proxy

forward :: foreach (c %L :: Colour) -> Proxy c
forward c = tag c

data Nat = Zero | Succ Nat

{-# NOINLINE tagNat #-}
tagNat :: foreach (n %L :: Nat) -> Proxy n
tagNat _ = Proxy

forwardSucc :: foreach (n %L :: Nat) -> Proxy ('Succ n)
forwardSucc n = tagNat (Succ n)
