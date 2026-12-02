{-# LANGUAGE DependentTypes, MagicHash, NoListTuplePuns, TypeFamilies #-}
module DependentUnliftedKindsMismatch where

import Data.Type.Equality ((:~:) (Refl))
import GHC.Exts (Int#)

type family IsZero (x :: Int#) :: Bool where
  IsZero 0# = True
  IsZero _ = False

badKindWord :: IsZero 0## :~: True
badKindWord = Refl

badKindChar :: IsZero 'a'# :~: True
badKindChar = Refl

badValue :: IsZero 1# :~: True
badValue = Refl
