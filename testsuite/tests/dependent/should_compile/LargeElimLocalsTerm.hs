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
