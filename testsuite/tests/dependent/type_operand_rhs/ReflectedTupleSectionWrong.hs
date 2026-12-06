{-# LANGUAGE DependentTypes, TupleSections #-}
module ReflectedTupleSectionWrong where

import Type.Reflection (TypeRep)

wrong :: Int -> (Int, TypeRep (Int -> Bool))
wrong = (, Bool -> Int)
