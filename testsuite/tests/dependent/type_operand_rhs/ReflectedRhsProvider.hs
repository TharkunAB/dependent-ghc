{-# LANGUAGE DependentTypes, ExplicitNamespaces #-}
module ReflectedRhsProvider (T(..), bare, herald, scoped, punnedType) where

import Data.Kind (Type)
import Type.Reflection (TypeRep)

bare, herald :: TypeRep (Int -> Bool)
bare = Int -> Bool
herald = type (Int -> Bool)

scoped :: foreach (a :: Type) -> TypeRep (a -> Bool)
scoped a = a -> Bool

data T = T

punnedType :: TypeRep T
punnedType = type T
