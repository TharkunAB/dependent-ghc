{-# LANGUAGE GAcoDTs #-}
{-# LANGUAGE Strict #-}

module Main (main) where

import Control.Exception (ErrorCall, displayException, evaluate, try)
import Data.List (isInfixOf)

data Box where
  strict :: Box -> Bool
  lazy :: Box -> Bool

make :: Bool -> Bool -> Box
strict (make _ second) = True
lazy (make first ~second) = first

main :: IO ()
main = do
  _ <- evaluate (make (error "first") (error "second"))
  demanded <- try (evaluate (strict (make True (error "strict argument"))))
  case demanded of
    Left exception | "strict argument" `isInfixOf` displayException (exception :: ErrorCall) ->
      putStrLn "selected strict argument"
    _ -> error "the selected observation did not force its strict argument"
  print (lazy (make True (error "lazy argument")))
