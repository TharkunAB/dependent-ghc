{-# LANGUAGE DependentTypes #-}
module Main where

import NestedCaller (computed, earlier, known, ordered)
import NestedProvider (Ix (Token), Out (Result), bitId)

result :: Out b -> (Bool, Bool)
result (Result bit mark) = (bit, mark)

main :: IO ()
main = print (bitId True, result (earlier False (Token False False)), result (known True (Token True False)),
              result (computed False (Token False False)), result (computed True (Token True True)),
              result (ordered True (Token True False) (Token False True)),
              result (ordered True (Token False True) (Token True False)))
