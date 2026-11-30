{-# LANGUAGE DependentTypes #-}
-- A type pattern cannot bind a type variable that follows a retained field.
module RetainedFieldLateTyPatFail where

data Nat = Z | S Nat

data Tag (n :: Nat) = MkTag

data Q (n :: Nat) (t :: Tag n) = MkQ

data Ix where
  MkIx :: foreach (n :: Nat) -> forall (t :: Tag n). Q n t -> Ix

size :: Ix -> Nat
size (MkIx n @t _) = n
