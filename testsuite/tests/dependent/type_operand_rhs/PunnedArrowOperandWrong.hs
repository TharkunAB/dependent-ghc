{-# LANGUAGE DependentTypes #-}
module PunnedArrowOperandWrong where

import Type.Reflection (TypeRep)

data T = T

wrong :: TypeRep (T -> Bool)
wrong = T -> Bool
