{-# LANGUAGE DependentTypes, TypeApplications #-}
module Main (main) where

import ReflectedRhsProvider
    (Choice(..), T(..), bare, guarded, herald, scoped, punnedType)
import Type.Reflection (typeRep)

main :: IO ()
main = case T of
    T -> print (bare == typeRep @(Int -> Bool) && bare == herald
                && bare == guarded IntToBool
                && guarded BoolToInt == typeRep @(Bool -> Int)
                && bare == scoped Int && punnedType == typeRep @T)
