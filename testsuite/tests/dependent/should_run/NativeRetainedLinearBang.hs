{-# LANGUAGE BangPatterns, DependentTypes, LinearTypes #-}
module Main where

import Control.Exception (SomeException, displayException, evaluate, try)
import Data.List (isInfixOf)
import Data.Type.Equality ((:~:)(Refl))
import NativeRetainedLinearBangProvider

withErased :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) (flag %1 :: Bool) -> (Bool, e :~: e, flag :~: flag)
withErased _ (Wrap A) !flag = (flag, Refl, Refl)
withErased _ (Wrap _) flag = (flag, Refl, Refl)
withErased _ Other flag = (flag, Refl, Refl)

viaCall :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) (flag %1 :: Bool) -> (Bool, flag :~: flag)
viaCall _ (Wrap A) flag = consume flag
viaCall _ (Wrap _) flag = consume flag
viaCall _ Other flag = consume flag

observe :: String -> a -> IO ()
observe tag expression = do
  result <- try (evaluate (expression `seq` ())) :: IO (Either SomeException ())
  case result of
    Right () -> putStrLn (tag ++ " returned")
    Left err
      | "linear-bottom" `isInfixOf` displayException err -> putStrLn (tag ++ " flag")
      | otherwise -> fail (tag ++ ": " ++ displayException err)

main :: IO ()
main = do
  let flag = error "linear-bottom" :: Bool
  observe "fresh binder partial" (withErased Zero (Wrap A))
  observe "fresh binder A" (withErased Zero (Wrap A) flag)
  observe "fresh binder B" (withErased Zero (Wrap B) flag)
  observe "fresh binder B field" (case withErased Zero (Wrap B) flag of (b, _, _) -> b)
  observe "lazy retained call" (viaCall Zero (Wrap A) flag)
