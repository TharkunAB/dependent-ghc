{-# LANGUAGE DependentTypes, MultiWayIf, TypeApplications, ViewPatterns #-}
module Main (main) where

import Type.Reflection (TypeRep, typeRep)

-- Pattern guard `let` directly before `->` must close via layout.
guardLet :: [Int] -> Int
guardLet xs = case xs of
  [x] | x > 0
      , let y = x + 1 ->
    case [y | y > 0] of
      [z] -> z
      _   -> 0
  _ -> -1

-- Pattern guard `let ... where ...` directly before `->`.
guardLetWhere :: Int -> Int
guardLetWhere n = case n of
  x | x > 0, let a = b where b = x + 10 -> a
  _ -> 0

-- Pattern guard with a guarded `let` directly before `->`.
guardLetGuarded :: Int -> Int
guardLetGuarded n = case n of
  x | x >= 0
    , let a | x > 0 = x + 100
            | otherwise = 0 -> a
  _ -> -1

-- MultiWayIf guard `let` directly before `->`.
multiIfLet :: Int -> Int
multiIfLet n = if
  | n > 0, let m = n * 2 -> m
  | otherwise            -> 0

-- View pattern with `case ... where ...` directly before `->`.
viewCaseWhere :: Int -> Int
viewCaseWhere (case () of _ -> (+ y) where y = 2 -> z) = z

-- Top-level `where` clause still accepts a bare function type.
whereReflected :: TypeRep (Int -> Bool)
whereReflected = helper
  where
    helper :: TypeRep (Int -> Bool)
    helper = Int -> Bool

-- Class default and instance methods still accept a bare function type.
class HasRep a where
  getRep :: a -> TypeRep (Int -> Bool)
  getRep _ = Int -> Bool

instance HasRep () where
  getRep () = Int -> Bool

instance HasRep Int

main :: IO ()
main = print
  ( guardLet [5] == 6
 && guardLetWhere 5 == 15
 && guardLetGuarded 5 == 105
 && guardLetGuarded 0 == 0
 && multiIfLet 5 == 10
 && viewCaseWhere 99 == 101
 && whereReflected == typeRep @(Int -> Bool)
 && getRep () == typeRep @(Int -> Bool)
 && getRep (0 :: Int) == typeRep @(Int -> Bool)
  )
