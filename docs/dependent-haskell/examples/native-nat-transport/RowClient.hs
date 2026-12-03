{-# LANGUAGE DataKinds, DependentTypes, GADTs, ScopedTypeVariables, TypeApplications #-}
module Main (main) where

import GHC.TerminationMode (L)
import Sample.Rows (Join, Length(..), Row(..))
import Sample.Transport (retag)

{-# NOINLINE relay #-}
relay :: forall (n %L :: Length) a. Row (Join n 'Start) a -> Row n a
relay = retag @n @a

main :: IO ()
main = case relay @('Next 'Start) @Int (Cell 27 End) of
  Cell value End -> print value
