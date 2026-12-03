{-# LANGUAGE DependentTypes #-}
module Main (main) where

import Data.Type.Equality ((:~:)(Refl))
import GHC.TerminationMode (L)
import NatNativeBoxedAssoc (assoc)
import NativeNatSchema (Append, Count(..))

{-# NOINLINE observe #-}
observe ::
  forall (n %L :: Count) (m %L :: Count) (k %L :: Count).
  Append (Append n m) k :~: Append n (Append m k)
observe = assoc @n @m @k

main :: IO ()
main =
  let proof = observe @('More 'Empty) @'Empty @('More 'Empty)
  in proof `seq` case proof of Refl -> putStrLn "Refl"
