{-# LANGUAGE BangPatterns, DependentTypes #-}
module Main where

import Control.Exception (ErrorCall, evaluate, try)
import GHC.Exists

data Render a = Render a (a -> String)
newtype ShowEntry a = ShowEntry (Show a /\ a)
data Nested a = Nested { components :: (Render a, a) }
data Product a b = a :*: b

infixPackage :: exists a. Show a /\ Product a (a -> String)
infixPackage = (33 :: Int) :*: show

nestedPackage :: exists a. Show a /\ Nested a
nestedPackage = Nested (Render (11 :: Int) show, 22)

package :: exists a. Show a /\ Render a
package = Render (42 :: Int) show

badPackage :: exists a. Show a /\ Render a
badPackage = error "unused package forced"

rendered :: String
rendered = let Render x render = package in render x ++ ":" ++ show x

nested :: String
nested = let Nested { components = (Render x render, y) } = nestedPackage
         in render x ++ ":" ++ show y

infixRendered :: String
infixRendered = let x :*: render = infixPackage in render x ++ ":" ++ show x

unused :: String
unused = let ~(Render x render) = badPackage in const "unused" (render x ++ show x)

forcePackage :: String
forcePackage = let !(Render _ _) = badPackage in "forced through let"

entry :: exists a. ShowEntry a
entry = ShowEntry (MkCPair (55 :: Int))

badEntry :: exists a. ShowEntry a
badEntry = error "unused newtype package forced"

newtypeRendered :: String
newtypeRendered = let ShowEntry paired = entry in show paired

newtypeUnused :: String
newtypeUnused = let ShowEntry paired = badEntry in const "unused" (show paired)

main :: IO ()
main = do
  putStrLn (rendered ++ ":" ++ unused ++ ":" ++ nested ++ ":" ++ infixRendered)
  putStrLn (newtypeRendered ++ ":" ++ newtypeUnused)
  forced <- try (evaluate forcePackage) :: IO (Either ErrorCall String)
  case forced of
    Left _ -> putStrLn "forced"
    Right _ -> putStrLn "unexpectedly lazy"
