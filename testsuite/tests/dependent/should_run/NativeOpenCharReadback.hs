{-# LANGUAGE DependentTypes #-}
module Main where

import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))
import NativeOpenCharReadbackProvider (literalChar (..))

characterProof :: forall (b :: Bool). Proxy b -> literalChar b :~: 'λ'
characterProof _ = Refl

main :: IO ()
main = case characterProof @True Proxy of
  Refl -> print (literalChar True == 'λ')
