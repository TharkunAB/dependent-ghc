{-# LANGUAGE BangPatterns, DependentTypes #-}
module Main where

import Control.Exception (ErrorCall, evaluate, try)
import GHC.Exists

data Render a = Render a (a -> String)

package :: exists a. Show a /\ Render a
package = Render (42 :: Int) show

badPackage :: exists a. Show a /\ Render a
badPackage = error "unused package forced"

rendered :: String
rendered = let Render x render = package in render x ++ ":" ++ show x

unused :: String
unused = let ~(Render x render) = badPackage in const "unused" (render x ++ show x)

forcePackage :: String
forcePackage = let !(Render _ _) = badPackage in "forced through let"

main :: IO ()
main = do
  putStrLn (rendered ++ ":" ++ unused)
  forced <- try (evaluate forcePackage) :: IO (Either ErrorCall String)
  case forced of
    Left _ -> putStrLn "forced"
    Right _ -> putStrLn "unexpectedly lazy"
