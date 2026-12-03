{-# LANGUAGE CPP, DataKinds, DependentTypes, ScopedTypeVariables, TypeApplications #-}
module Main (main) where

import Data.Proxy (Proxy(..))
import GHC.TerminationMode (L)
import qualified SystemDEErasedLogicalProvider as Paint

red :: Proxy 'Paint.Red
red = Paint.checked @'Paint.Red

forward :: forall (c %L :: Paint.Colour). Proxy c
forward = Paint.checked @c

green :: Proxy 'Paint.Green
green = forward @'Paint.Green

#ifdef PROGRAMMATIC
wrong :: forall (c :: Paint.Colour). Proxy c
wrong = Paint.checked @c
#endif
#ifdef NO_ARGUMENT
wrong :: Proxy 'Paint.Red
wrong = Paint.checked
#endif
#ifdef WILDCARD
wrong :: Proxy 'Paint.Red
wrong = Paint.checked @_
#endif

main :: IO ()
main = case (red, green) of
  (Proxy, Proxy) -> putStrLn "imported red,green"
