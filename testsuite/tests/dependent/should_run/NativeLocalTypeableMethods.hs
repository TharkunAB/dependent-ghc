{-# LANGUAGE DependentTypes, TypeOperators #-}
module Main (main) where

import Control.Exception (Exception, evaluate, throw, try)
import Data.Type.Equality ((:~:)(Refl))

data LocalException = LocalException deriving Show
instance Exception LocalException

class Mark a where
  mark :: a -> Bool

instance Mark Bool where
  mark True = False
  mark False = True

data Choice = First | Second deriving Eq

markProof :: mark True :~: False
markProof = Refl

eqProof :: (First == Second) :~: False
eqProof = Refl

main :: IO ()
main = case (markProof, eqProof) of
  (Refl, Refl) -> do
    print (mark True, First == Second)
    result <- try (evaluate (throw LocalException :: Bool))
    case result of
      Left LocalException -> putStrLn "caught"
      Right _ -> fail "expected LocalException"
