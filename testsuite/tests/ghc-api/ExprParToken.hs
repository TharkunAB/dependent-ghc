{-# LANGUAGE GADTs #-}

module Main (main) where

import Control.Monad (unless)
import Data.Data (Data, cast, gmapQ)
import Data.List (sort)
import qualified GHC
import GHC.Driver.Backend (noBackend)
import GHC.Driver.Session (DynFlags(backend))
import GHC.Hs (GhcPs, GhcRn, GhcTc, HsExpr(HsPar), HsType(HsParTy), Pat(ParPat))
import GHC.Parser.Annotation (EpToken(EpTok), EpaLocation'(EpaSpan), noEpTok)
import GHC.Types.SrcLoc (SrcSpan(RealSrcSpan), srcSpanStartLine, srcSpanStartCol,
                         srcSpanEndLine, srcSpanEndCol)
import System.Environment (getArgs)

type Span4 = (Int, Int, Int, Int)

data Mark
  = Written Span4 Span4
  | Unwritten
  | Unanchored
  deriving (Eq, Ord, Show)

mark :: (EpToken "(", EpToken ")") -> Mark
mark (EpTok (EpaSpan (RealSrcSpan openLoc _)), EpTok (EpaSpan (RealSrcSpan closeLoc _))) =
  Written (span4 openLoc) (span4 closeLoc)
  where
    span4 loc = (srcSpanStartLine loc, srcSpanStartCol loc, srcSpanEndLine loc, srcSpanEndCol loc)
mark tok | tok == (noEpTok, noEpTok) = Unwritten
mark _ = Unanchored

tokens :: (Data a, Data b) => (b -> [Mark]) -> a -> [Mark]
tokens tokenOf syntax = maybe [] tokenOf (cast syntax) ++ concat (gmapQ (tokens tokenOf) syntax)

expect :: String -> [Mark] -> [Mark] -> IO ()
expect phase expected actual =
  unless (sort expected == sort actual) $
    fail (phase ++ ": expected " ++ show expected ++ ", got " ++ show actual)

parsedExpr :: HsExpr GhcPs -> [Mark]
parsedExpr (HsPar tok _) = [mark tok]
parsedExpr _ = []

renamedExpr :: HsExpr GhcRn -> [Mark]
renamedExpr (HsPar tok _) = [mark tok]
renamedExpr _ = []

checkedExpr :: HsExpr GhcTc -> [Mark]
checkedExpr (HsPar tok _) = [mark tok]
checkedExpr _ = []

parsedPattern :: Pat GhcPs -> [Mark]
parsedPattern (ParPat tok _) = [mark tok]
parsedPattern _ = []

renamedType :: HsType GhcRn -> [Mark]
renamedType (HsParTy tok _) = [mark tok]
renamedType _ = []

main :: IO ()
main = do
  [libdir] <- getArgs
  (parsed, renamed, checked) <- GHC.runGhc (Just libdir) $ do
    flags <- GHC.getSessionDynFlags
    GHC.setSessionDynFlags flags {backend = noBackend}
    target <- GHC.guessTarget "ExprParTokenInput.hs" Nothing Nothing
    GHC.setTargets [target]
    graph <- GHC.depanal [] False
    case GHC.mgModSummaries graph of
      [summary] -> do
        parsed <- GHC.parseModule summary
        checked <- GHC.typecheckModule GHC.StartAndStopTcMPlugins parsed
        case GHC.renamedSource checked of
          Just renamed -> pure (GHC.parsedSource parsed, renamed, GHC.typecheckedSource checked)
          Nothing -> fail "no renamed source"
      _ -> fail "expected one source module"

  let plainTok = Written (9,9,9,10) (9,14,9,15)
      appHeadTok = Written (12,11,12,12) (12,14,12,15)
      spliceTok = Written (15,14,15,15) (15,42,15,43)
      sigTypeTok = Written (20,18,20,19) (20,28,20,29)
      rtaOuterTok = Written (21,15,21,16) (21,27,21,28)
      rtaInnerTok = Written (21,22,21,23) (21,26,21,27)
      patTok = Written (25,3,25,4) (25,7,25,8)
      explicitPatTok = Written (26,8,26,9) (26,13,26,14)
  expect "parsed pattern parens" [patTok] (tokens parsedPattern parsed)
  expect "parsed expression parens" [plainTok, appHeadTok, spliceTok, rtaOuterTok, rtaInnerTok] (tokens parsedExpr parsed)
  expect "renamed expression parens" [Unwritten, Unwritten, plainTok, appHeadTok, spliceTok, rtaOuterTok, rtaInnerTok] (tokens renamedExpr renamed)
  expect "typechecked expression parens" [Unwritten, Unwritten, plainTok, appHeadTok] (tokens checkedExpr checked)
  expect "renamed type parens" [sigTypeTok, patTok, explicitPatTok] (tokens renamedType renamed)
  expect "type parens retained after typechecking" [rtaInnerTok] (tokens renamedType checked)
