{-# LANGUAGE AllowAmbiguousTypes, ClassMethodHeaders #-}
{-# OPTIONS_GHC -fwrite-source-equations #-}
module NativePromotedClassHeaderProvider where

import Data.Kind (Type)

data Key = Off | On
data Label
data Other

class Pick (a :: Type) (b :: Type) where
  pick @b @a :: a -> Bool

instance Pick Key Label where
  pick Off = False
  pick On = True

instance Pick Key Other where
  pick _ = False
