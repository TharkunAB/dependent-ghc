{-# LANGUAGE DependentTypes, TypeFamilies, UnboxedSums #-}
module Client where

import Data.Type.Equality ((:~:)(Refl))
import Provider

type family IsLeft (value :: (# Bool | Bool #)) :: Bool where
  IsLeft LeftTrue = True
  IsLeft RightTrue = False

type family IsLeftData (value :: SumData) :: Bool where
  IsLeftData ('WrapData value) = IsLeft value

type family IsLeftNewtype (value :: SumNewtype) :: Bool where
  IsLeftNewtype ('WrapNewtype value) = IsLeft value

left :: IsLeft LeftTrue :~: True
left = Refl

right :: IsLeft RightTrue :~: False
right = Refl

leftData :: IsLeftData LeftData :~: True
leftData = Refl

rightData :: IsLeftData RightData :~: False
rightData = Refl

leftNewtype :: IsLeftNewtype LeftNewtype :~: True
leftNewtype = Refl

rightNewtype :: IsLeftNewtype RightNewtype :~: False
rightNewtype = Refl
