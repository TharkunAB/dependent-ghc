{-# LANGUAGE DependentTypes #-}
module Main where

import GHC.Exists
import GHC.Tuple (Tuple2, Unit)
import GHC.Types (List)
import NativeExistsTierBProv

-- Nullary checked unpacking (bare variable and parenthesised variable).
getStr :: (Show a /\ String) -> String
getStr p = p

getStrPar :: (Show a /\ String) -> String
getStrPar p = (p)

getIntBare :: (Show a /\ Int) -> Int
getIntBare p = p

getIntEx :: (exists a. Show a /\ Int) -> Int
getIntEx p = p

mkIntEx :: exists a. Show a /\ Int
mkIntEx = Pack @(exists a. Show a /\ Int) @Bool ((12 :: Int) :: Show Bool /\ Int)

doLetHoist :: (Show a /\ Int) -> a -> IO String
doLetHoist p x = do
  let m = p + 1
  pure (show m ++ ":" ++ show x)

-- Expression-level IGiven hoisting across tuples, lists, if, let, and case.
useInTuple :: (Show a /\ Int) -> a -> Tuple2 Int String
useInTuple p x = (p + 1, show x)

sameInTuple :: (exists a. (Show a, Eq a) /\ a) -> Tuple2 Bool String
sameInTuple p = (p == p, show p)

useInList :: (Show a /\ Int) -> a -> List String
useInList p x = [show (p + 1), show x]

useInIf :: (Show a /\ Bool) -> a -> String
useInIf p x = if p then show x else "no"

useInIfCmp :: (Show a /\ Int) -> a -> String
useInIfCmp p x = if p > 0 then show x else "nonpos"

useInLet :: (Show a /\ Int) -> a -> String
useInLet p x = let n = p + 1 in show n ++ ":" ++ show x

useInLetSig :: (Show a /\ Int) -> a -> String
useInLetSig p x =
  let n :: Int
      n = p
  in show n ++ ":" ++ show x

useLetShowAndReturn :: (exists a. Show a /\ a) -> String
useLetShowAndReturn p =
  let r = showAndReturn p
  in fst r ++ "/" ++ show (snd r)

useLetPatShowAndReturn :: (exists a. Show a /\ a) -> String
useLetPatShowAndReturn p =
  let (s, x) = showAndReturn p
  in s ++ "|" ++ show x

useCaseLit :: (Show a /\ Int) -> a -> String
useCaseLit p x = case p of
  0 -> "zero"
  n -> show n ++ ":" ++ show x

useCaseScrutApp :: (Show a /\ Int) -> a -> String
useCaseScrutApp p x = case p + 1 of
  0 -> "zero"
  n -> show n ++ ":" ++ show x

-- Nested lambda scoping: y must stay inside its lambda while p's Given flows in.
nestedLambdaScope :: (Show a /\ Int) -> a -> Tuple2 Int ((exists b. Show b /\ b) -> String)
nestedLambdaScope p x = (p + 1, \y -> show x ++ "+" ++ show y)

-- Laziness checks: lazy NativeExistsQualUnpack never forces unused pairs.
lazyShadow :: (Show Int /\ Int) -> String
lazyShadow _ = show (3 :: Int)

lazyArg :: String -> Int
lazyArg _ = 99

unbox :: Box -> String
unbox (MkBox x) = show x

mkBoth :: Bool -> exists a. (Show a, Eq a) /\ a
mkBoth True  = (5 :: Int)
mkBoth False = "bb"

main :: IO Unit
main = do
  -- Cross-module multi-binder, interleaved, chained, and list existentials.
  putStrLn (show (mkMulti True))
  putStrLn (show (mkMulti False))
  putStrLn (show (mkInterleaved True))
  putStrLn (show (mkInterleavedInf False))
  putStrLn (let p = mkChained True in if p == p then show p else "bad")
  putStrLn (show (mkExList True))
  putStrLn (show (mkExList False))
  -- Existential lambdas (including interleaved exists + /\).
  putStrLn (snd (mkExLamCall 41))
  putStrLn (case mkInterleavedLam 7 of (a, b, s) -> show a ++ "," ++ show b ++ "," ++ s)
  -- foreach + exists, GADT holding exists, higher-order caller, forall+exists sig.
  putStrLn (show (mkForEachEx True))
  putStrLn (show (mkForEachEx False))
  putStrLn (unbox (MkBox (99 :: Int)))
  putStrLn (applyShow show (mkForEachEx False))
  putStrLn (showWithExtra (1 :: Int, True))
  -- Nullary checked unpacking.
  putStrLn (getStr ("ok" :: Show Int /\ String))
  putStrLn (getStrPar ("par" :: Show Int /\ String))
  print (getIntBare ((11 :: Int) :: Show Bool /\ Int))
  print (getIntEx mkIntEx)
  -- Expression-level hoisting across tuples, lists, if, let, case.
  print (useInTuple ((4 :: Int) :: Show Char /\ Int) 'q')
  print (sameInTuple (mkBoth True))
  print (useInList ((4 :: Int) :: Show Char /\ Int) 'q')
  putStrLn (useInIf (True :: Show Char /\ Bool) 'a')
  putStrLn (useInIfCmp ((2 :: Int) :: Show Char /\ Int) 'b')
  putStrLn (useInLet ((6 :: Int) :: Show Char /\ Int) 'c')
  putStrLn (useInLetSig ((6 :: Int) :: Show Char /\ Int) 'd')
  putStrLn (useLetShowAndReturn (mkForEachEx True))
  putStrLn (useLetPatShowAndReturn (mkForEachEx False))
  putStrLn (useCaseLit ((8 :: Int) :: Show Char /\ Int) 'e')
  putStrLn (useCaseScrutApp ((8 :: Int) :: Show Char /\ Int) 'f')
  -- Nested lambda scoping.
  case nestedLambdaScope ((3 :: Int) :: Show Char /\ Int) 'k' of
    (n, f) -> putStrLn (show n ++ ":" ++ f (mkForEachEx True))
  -- do-notation bind and let.
  x <- getShowable True
  putStrLn (show x)
  s <- doLetHoist ((5 :: Int) :: Show Char /\ Int) 'w'
  putStrLn s
  -- Laziness preservation.
  print (fst (1 :: Int, show (error "boom-tup" :: Show Int /\ Int)))
  putStrLn (head ["ok", show (error "boom-list" :: Show Int /\ Int)])
  putStrLn (let n = (error "boom-let" :: Show Int /\ Int) + (1 :: Int) in "lazy-let")
  putStrLn (if False then show (error "boom-if" :: Show Int /\ Int) else "lazy-if")
  putStrLn (lazyShadow (error "boom-unused" :: Show Int /\ Int))
  print (lazyArg (show (error "boom-arg" :: Show Int /\ Int)))
