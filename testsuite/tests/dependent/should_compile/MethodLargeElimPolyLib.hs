{-# LANGUAGE DataKinds, DependentTypes, FlexibleInstances, ScopedTypeVariables #-}
module MethodLargeElimPolyLib where

import Data.Kind (Type)
import Data.Proxy (Proxy)

data Box a = Empty | Full a

class HasType a where
  result :: a -> Type

instance forall a. HasType (Box a) where
  result Empty = Bool
  result (Full _) = Proxy a
