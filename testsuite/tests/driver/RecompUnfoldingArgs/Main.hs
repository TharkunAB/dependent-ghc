module Main where

import Provider (pairs, triple)

main :: IO ()
main = print (triple 3 5, pairs 7 [11])
