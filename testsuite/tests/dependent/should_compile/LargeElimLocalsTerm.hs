{-# LANGUAGE DataKinds, DependentTypes, GADTs, ScopedTypeVariables #-}
module LargeElimLocalsTerm where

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
