{-# LANGUAGE AllowAmbiguousTypes, DependentTypes, TemplateHaskell #-}
-- A declaration splice separates two declaration groups. Both groups need a
-- family that does not have the name of a declaration. See Note [Names of
-- synthesized families] in GHC.Tc.Gen.HsType.
module SynthNamesGroupsLib where

import Data.Proxy (Proxy (..))
import Data.Type.Equality ((:~:) (Refl))
import GHC.Matchability (Matchability (..))

data Nat = Z | S Nat
data Q = Q Nat Nat Nat Nat

k :: (Nat -> r) -> Bool -> r
k f True = f Z
k f False = f (S Z)

one
  :: forall (f :: Nat %Matchable -> Nat %Matchable -> Nat %Matchable -> Nat %Matchable -> Q)
            (a :: Nat) (b :: Nat)
  . k (f a b a) True :~: f a b a Z
one = Refl

caseInt (_ :: Proxy (b :: Bool)) = (Proxy :: Proxy (case b of { True -> Int; False -> Bool }))

localInt (_ :: Proxy (b :: Bool)) = go
  where
    go :: Proxy (case b of { True -> Int; False -> Bool })
    go = Proxy

$(pure [])

two
  :: forall (f :: Nat %Matchable -> Nat %Matchable -> Nat %Matchable -> Nat %Matchable -> Q)
            (a :: Nat) (b :: Nat)
  . k (f a b b) True :~: f a b b Z
two = Refl

caseChar (_ :: Proxy (b :: Bool)) = (Proxy :: Proxy (case b of { True -> Char; False -> Bool }))

localChar (_ :: Proxy (b :: Bool)) = go
  where
    go :: Proxy (case b of { True -> Char; False -> Bool })
    go = Proxy
