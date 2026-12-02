module Main where

import Control.Exception (evaluate)
import Control.Monad (replicateM_)
import Foreign.StablePtr
import GHC.Compact
import System.Mem (performBlockingMajorGC)
import System.Mem.StableName
import System.Mem.Weak

type Observation = (Weak [Int], StableName [Int])

{-# NOINLINE preparePlain #-}
preparePlain :: IO (StablePtr [Int], Observation)
preparePlain = do
  root <- evaluate (replicate 90000 (7 :: Int))
  _ <- evaluate (length root)
  key <- evaluate (drop 60000 root)
  weak <- mkWeakPtr key Nothing
  name <- makeStableName key
  stable <- newStablePtr root
  pure (stable, (weak, name))

{-# NOINLINE prepareCompact #-}
prepareCompact :: IO (StablePtr (Compact [Int]), Observation)
prepareCompact = do
  compacted <- compact (replicate 90000 (7 :: Int))
  replicateM_ 2 performBlockingMajorGC
  key <- evaluate (drop 60000 (getCompact compacted))
  weak <- mkWeakPtr key Nothing
  name <- makeStableName key
  stable <- newStablePtr compacted
  pure (stable, (weak, name))

observe :: String -> [Int] -> Observation -> IO ()
observe label root (weak, name) = do
  key <- evaluate (drop 60000 root)
  weakValue <- deRefWeak weak
  nameAfter <- makeStableName key
  putStrLn (label ++ " weak=" ++ show (maybe False (const True) weakValue) ++
            " stable=" ++ show (eqStableName name nameAfter) ++
            " length=" ++ show (length key))

main :: IO ()
main = do
  (plain, plainObservation) <- preparePlain
  replicateM_ 2 performBlockingMajorGC
  plainRoot <- deRefStablePtr plain
  observe "PLAIN" plainRoot plainObservation
  freeStablePtr plain
  (compacted, compactObservation) <- prepareCompact
  replicateM_ 2 performBlockingMajorGC
  compactRoot <- deRefStablePtr compacted
  observe "COMPACT" (getCompact compactRoot) compactObservation
  freeStablePtr compacted
