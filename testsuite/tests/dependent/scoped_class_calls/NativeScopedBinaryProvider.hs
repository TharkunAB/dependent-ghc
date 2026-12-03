{-# LANGUAGE DataKinds, DependentTypes, GADTs, ScopedTypeVariables #-}
module NativeScopedBinaryProvider (Tagged(..), eqTagged, maxTagged, appendTagged) where

data Tagged (v :: a) where
    Tagged :: a -> Tagged (v :: a)

tag :: forall a. foreach (v :: a) -> Tagged v
tag v = Tagged @a @v v

eqTagged :: forall a. Eq a => foreach (x :: a) -> foreach (y :: a)
         -> Tagged (x == y)
eqTagged x y = tag (x == y)

maxTagged :: forall a. Ord a => foreach (x :: a) -> foreach (y :: a)
          -> Tagged (max x y)
maxTagged x y = tag (max x y)

appendTagged :: forall a. Semigroup a => foreach (x :: a) -> foreach (y :: a)
             -> Tagged (x <> y)
appendTagged x y = tag (x <> y)
