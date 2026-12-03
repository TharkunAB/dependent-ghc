{-# LANGUAGE DependentTypes, TypeApplications #-}
module Main (main) where

import ReflectedRhsProvider (T(..), bare, herald, scoped, punnedType)
import Type.Reflection (typeRep)

main :: IO ()
main = case T of
    T -> print (bare == typeRep @(Int -> Bool) && bare == herald
                && bare == scoped Int && punnedType == typeRep @T)
