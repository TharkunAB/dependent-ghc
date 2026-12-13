{-# LANGUAGE DataKinds, DependentTypes, GADTs, LogicalTypes, ScopedTypeVariables #-}
module LargeElimLocalsTerm where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))

whereTerm :: False :~: False
whereTerm = pf
  where
    negateBit :: Bool -> Bool
    negateBit True = False
    negateBit False = True
    pf :: negateBit True :~: False
    pf = Refl

letTerm :: True :~: True
letTerm =
  let negateBit :: Bool -> Bool
      negateBit True = False
      negateBit False = True
      pf :: negateBit False :~: True
      pf = Refl
  in pf

-- The local table abstracts the retained index as an operand.
data Nat = Z | S Nat

whereCapture :: foreach (n %L :: Nat) -> Proxy (S n)
whereCapture n = case step of Refl -> Proxy
  where
    outputLength :: Bool -> Nat
    outputLength False = n
    outputLength True = S n

    step :: outputLength True :~: S n
    step = Refl

data Box = Box { getNat :: Nat }

-- Both captures have the same type. Each branch must select its own index.
choose :: foreach (z %L :: Nat) (a %L :: Nat) -> Proxy '(z, a)
choose z a =
  let pick :: Bool -> Nat
      pick False = getNat (Box a)
      pick True = z

      proof :: '(pick True, pick False) :~: '(z, a)
      proof = Refl
  in case proof of Refl -> Proxy
