{-# LANGUAGE DependentTypes #-}
module ReflectedSigWrong where

import Type.Reflection (TypeRep)

wrong :: TypeRep (Int -> Bool)
wrong = (Bool -> Int) :: TypeRep (Bool -> Int)
