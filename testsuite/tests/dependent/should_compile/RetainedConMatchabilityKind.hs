{-# LANGUAGE DependentTypes, GADTs #-}

-- The kind of a datatype quantifies over a matchability, and a constructor
-- has a retained existential. The index of the result type keeps the
-- matchability of the constructor signature.
module RetainedConMatchabilityKind where

import Data.Kind (Type)
import Data.Type.Equality ((:~:))
import GHC.Matchability (Matchability)

type Retained :: forall {a :: Type} {m :: Matchability}. (a %m -> a %m -> a) -> Type
data Retained op where
  MkRetained ::
    forall (a :: Type) {m :: Matchability} (op :: a %m -> a %m -> a).
    foreach (i :: a) -> (i :~: i) -> Retained op

-- A match on the constructor.
unRetained :: forall {a :: Type} {m :: Matchability} (op :: a %m -> a %m -> a). Retained op -> ()
unRetained (MkRetained _ _) = ()

-- No kind signature: GHC infers the kind of the datatype.
data RetainedN op where
  MkRetainedN ::
    forall (a :: Type) {m :: Matchability} (op :: a %m -> a %m -> a).
    foreach (i :: a) -> (i :~: i) -> RetainedN op

-- The carrier is a visible binder of the kind.
type RetainedV :: forall (a :: Type) -> forall {m :: Matchability}. (a %m -> a %m -> a) -> Type
data RetainedV a op where
  MkRetainedV ::
    forall (a :: Type) {m :: Matchability} (op :: a %m -> a %m -> a).
    foreach (i :: a) -> (i :~: i) -> RetainedV a op
