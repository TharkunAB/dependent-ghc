{-# LANGUAGE ClassMethodHeaders, MultiParamTypeClasses, PolyKinds #-}
module VisibleClassVarsPolyMixProvider (PolyMix (..)) where

class PolyMix (a :: k1) (b :: k2) where
  pmix @b a :: Int

instance PolyMix Int Bool where
  pmix Int = 42

instance PolyMix Maybe Int where
  pmix Maybe = 99
