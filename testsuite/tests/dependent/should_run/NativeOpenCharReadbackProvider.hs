{-# LANGUAGE DependentTypes #-}
module NativeOpenCharReadbackProvider
  ( literalChar (..)
  , hiddenChar
  ) where

literalChar :: Bool -> Char
literalChar _ = 'λ'

hiddenChar :: Bool -> Char
hiddenChar _ = 'λ'
