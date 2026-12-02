{-# LANGUAGE AllowAmbiguousTypes, ClassMethodHeaders, DependentTypes #-}
{-# LANGUAGE FlexibleContexts, PolyKinds, RequiredTypeArguments, TypeAbstractions #-}
module NativeScopedRigidHeaderProvider where

import Data.Kind (Constraint, Type)
import Data.Proxy (Proxy)

data Label

type Poly :: forall k. k -> Type -> Constraint
class Poly @k (a :: k) b where
  pick b @k @a :: Proxy a -> Bool

type Super :: forall k. k -> Constraint
class Poly @k a Label => Super @k (a :: k)

type OtherSuper :: forall k. k -> Constraint
class Poly @k a Label => OtherSuper @k (a :: k)

data Tagged (b :: Bool) = Tagged Bool

tag :: foreach (b :: Bool) -> Tagged b
tag b = Tagged b

scoped :: forall k (a :: k). Poly @k a Label
       => foreach (x :: Proxy a) -> Tagged (pick Label @k @a x)
scoped x = tag (pick Label @k @a x)

scopedSuper :: forall k (a :: k). Super @k a
            => foreach (x :: Proxy a) -> Tagged (pick Label @k @a x)
scopedSuper x = tag (pick Label @k @a x)
