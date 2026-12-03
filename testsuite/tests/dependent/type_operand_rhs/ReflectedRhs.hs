{-# LANGUAGE DependentTypes, TypeApplications #-}
module Main (main) where

import ReflectedRhsProvider
    (Choice(..), T(..), bare, guarded, herald, scoped, punnedType,
     reflectThen, reflectElse)
import Type.Reflection (typeRep)

main :: IO ()
main = case T of
    T -> print (bare == typeRep @(Int -> Bool) && bare == herald
                && bare == guarded IntToBool
                && guarded BoolToInt == typeRep @(Bool -> Int)
                && bare == scoped Int && punnedType == typeRep @T
                && bare == reflectThen True (error "unused else branch")
                && bare == reflectThen False herald
                && bare == reflectElse False (error "unused then branch")
                && bare == reflectElse True herald)
