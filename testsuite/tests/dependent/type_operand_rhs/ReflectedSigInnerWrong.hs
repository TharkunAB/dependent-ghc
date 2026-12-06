{-# LANGUAGE DependentTypes #-}
module ReflectedSigInnerWrong where

import Type.Reflection (TypeRep)

wrong :: TypeRep (Int -> Bool)
wrong = (Bool -> Int) :: TypeRep (Int -> Bool)
