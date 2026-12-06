{-# LANGUAGE GADTs #-}

module Main (main) where

import Control.Monad (unless)
import Data.Data (Data, cast, gmapQ)
import Data.List (sort)
import qualified GHC
import GHC.Driver.Backend (noBackend)
import GHC.Driver.Session (DynFlags(backend))
import GHC.Hs (GhcRn, HsExpr(HsUntypedSplice), HsType(HsSpliceTy),
               HsUntypedSpliceResult(..), locA)
import GHC.Types.SrcLoc (GenLocated(L), SrcSpan(RealSrcSpan),
                         srcSpanStartLine)
import GHC.Utils.Outputable (Outputable(ppr), SDocContext(..),
                             defaultSDocContext, renderWithContext)
import System.Environment (getArgs)

collect :: (Data a, Data b) => (b -> [c]) -> a -> [c]
collect f x = maybe [] f (cast x) ++ concat (gmapQ (collect f) x)

realLine :: SrcSpan -> Maybe Int
realLine (RealSrcSpan loc _) = Just (srcSpanStartLine loc)
realLine _ = Nothing

exprSpliceLines :: HsExpr GhcRn -> [Maybe Int]
exprSpliceLines (HsUntypedSplice (HsUntypedSpliceTop _ (L l _)) _) = [realLine (locA l)]
exprSpliceLines _ = []

typeSpliceLines :: HsType GhcRn -> [Maybe Int]
typeSpliceLines (HsSpliceTy (HsUntypedSpliceTop _ (L l _)) _) = [realLine (locA l)]
typeSpliceLines _ = []

pprNoUniques :: Outputable a => a -> String
pprNoUniques = renderWithContext defaultSDocContext { sdocSuppressUniques = True } . ppr

nestedExprPpr :: HsExpr GhcRn -> [String]
nestedExprPpr e@(HsUntypedSplice (HsUntypedSpliceNested _) _) = [pprNoUniques e]
nestedExprPpr _ = []

nestedTypePpr :: HsType GhcRn -> [String]
nestedTypePpr t@(HsSpliceTy (HsUntypedSpliceNested _) _) = [pprNoUniques t]
nestedTypePpr _ = []

topExprPpr :: HsExpr GhcRn -> [String]
topExprPpr e@(HsUntypedSplice (HsUntypedSpliceTop _ _) _) = [pprNoUniques e]
topExprPpr _ = []

topTypePpr :: HsType GhcRn -> [String]
topTypePpr t@(HsSpliceTy (HsUntypedSpliceTop _ _) _) = [pprNoUniques t]
topTypePpr _ = []

expect :: (Eq a, Ord a, Show a) => String -> [a] -> [a] -> IO ()
expect label expected actual =
  unless (sort expected == sort actual) $
    fail (label ++ ": expected " ++ show expected ++ ", got " ++ show actual)

main :: IO ()
main = do
  [libdir] <- getArgs
  (renamed, checked) <- GHC.runGhc (Just libdir) $ do
    flags <- GHC.getSessionDynFlags
    GHC.setSessionDynFlags flags {backend = noBackend}
    target <- GHC.guessTarget "UntypedSpliceLocInput.hs" Nothing Nothing
    GHC.setTargets [target]
    graph <- GHC.depanal [] False
    case GHC.mgModSummaries graph of
      [summary] -> do
        parsed <- GHC.parseModule summary
        checked <- GHC.typecheckModule GHC.StartAndStopTcMPlugins parsed
        case GHC.renamedSource checked of
          Just renamed -> pure (renamed, GHC.typecheckedSource checked)
          Nothing -> fail "no renamed source"
      _ -> fail "expected one source module"

  expect "renamed expression splice lines" [Just 11, Just 17] (collect exprSpliceLines renamed)
  expect "renamed type splice lines" [Just 13] (collect typeSpliceLines renamed)
  expect "typechecked T2T splice lines" [Just 17] (collect typeSpliceLines checked)
  expect "top expression splice ppr" ["(->) Int Bool", "True"] (collect topExprPpr renamed)
  expect "top type splice ppr" ["Bool"] (collect topTypePpr renamed)
  expect "nested expression splice ppr" ["$q"] (collect nestedExprPpr renamed)
  expect "nested type splice ppr" ["$q"] (collect nestedTypePpr renamed)
