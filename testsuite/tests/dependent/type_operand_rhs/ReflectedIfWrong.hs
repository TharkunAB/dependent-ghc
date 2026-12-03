{-# LANGUAGE DependentTypes #-}
module ReflectedIfWrong where

import Type.Reflection (TypeRep)

wrong :: Bool -> TypeRep (Int -> Bool)
wrong b = if b then (Bool -> Int) else type (Int -> Bool)
