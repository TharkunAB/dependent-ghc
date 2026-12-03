{-# LANGUAGE DependentTypes, ExplicitNamespaces, GADTs #-}
module ReflectedRhsProvider
    (Choice(..), T(..), bare, guarded, herald, scoped, punnedType) where

import Data.Kind (Type)
import Type.Reflection (TypeRep)

bare, herald :: TypeRep (Int -> Bool)
bare = Int -> Bool
herald = type (Int -> Bool)

scoped :: foreach (a :: Type) -> TypeRep (a -> Bool)
scoped a = a -> Bool

data Choice a where
    IntToBool :: Choice (Int -> Bool)
    BoolToInt :: Choice (Bool -> Int)

guarded :: Choice a -> TypeRep a
guarded choice
    | IntToBool <- choice = Int -> Bool
    | BoolToInt <- choice = Bool -> Int

data T = T

punnedType :: TypeRep T
punnedType = type T
