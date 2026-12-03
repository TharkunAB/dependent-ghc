{-# LANGUAGE GADTs #-}

module Main (main) where

import Control.Monad (unless)
import Data.Data (Data, cast, gmapQ)
import Data.List (sort)
import qualified GHC
import GHC.Driver.Backend (noBackend)
import GHC.Driver.Session (DynFlags(backend))
import GHC.Hs (GhcPs, GhcRn, GhcTc, HsExpr(ExprWithTySig), HsType(HsKindSig), Pat(SigPat))
import GHC.Parser.Annotation (EpUniToken(EpUniTok), EpaLocation'(EpaSpan),
                              IsUnicodeSyntax(..), TokDcolon, noEpUniTok)
import GHC.Types.SrcLoc (SrcSpan(RealSrcSpan), srcSpanStartLine, srcSpanStartCol,
                         srcSpanEndLine, srcSpanEndCol)
import System.Environment (getArgs)

data Mark
  = Written IsUnicodeSyntax (Int, Int, Int, Int)
  | Unwritten
  | Unanchored
  deriving (Eq, Ord, Show)

mark :: TokDcolon -> Mark
mark (EpUniTok (EpaSpan (RealSrcSpan loc _)) spelling) =
  Written spelling (srcSpanStartLine loc, srcSpanStartCol loc, srcSpanEndLine loc, srcSpanEndCol loc)
mark tok | tok == noEpUniTok = Unwritten
mark _ = Unanchored

tokens :: (Data a, Data b) => (b -> [Mark]) -> a -> [Mark]
tokens tokenOf syntax = maybe [] tokenOf (cast syntax) ++ concat (gmapQ (tokens tokenOf) syntax)

expect :: String -> [Mark] -> [Mark] -> IO ()
expect phase expected actual =
  unless (sort expected == sort actual) $
    fail (phase ++ ": expected " ++ show expected ++ ", got " ++ show actual)

parsedExpr :: HsExpr GhcPs -> [Mark]
parsedExpr (ExprWithTySig tok _ _) = [mark tok]
parsedExpr _ = []

renamedExpr :: HsExpr GhcRn -> [Mark]
renamedExpr (ExprWithTySig tok _ _) = [mark tok]
renamedExpr _ = []

checkedExpr :: HsExpr GhcTc -> [Mark]
checkedExpr (ExprWithTySig tok _ _) = [mark tok]
checkedExpr _ = []

parsedPattern :: Pat GhcPs -> [Mark]
parsedPattern (SigPat tok _ _) = [mark tok]
parsedPattern _ = []

renamedKind :: HsType GhcRn -> [Mark]
renamedKind (HsKindSig tok _ _) = [mark tok]
renamedKind _ = []

main :: IO ()
main = do
  [libdir] <- getArgs
  (parsed, renamed, checked) <- GHC.runGhc (Just libdir) $ do
    flags <- GHC.getSessionDynFlags
    GHC.setSessionDynFlags flags {backend = noBackend}
    target <- GHC.guessTarget "ExprSigTokenInput.hs" Nothing Nothing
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

  -- The kind signatures intentionally use the opposite spelling.
  let exprTokens = [Written NormalSyntax (7,32,7,34), Written UnicodeSyntax (8,35,8,36)]
      kindTokens = [Unwritten, Written UnicodeSyntax (7,41,7,42), Written NormalSyntax (8,43,8,45)]
      patternTokens = [Written NormalSyntax (13,16,13,18), Written UnicodeSyntax (14,18,14,19)]
      explicitPatternTokens = [Written NormalSyntax (15,22,15,24), Written UnicodeSyntax (16,27,16,28)]
  expect "parsed pattern signatures" patternTokens (tokens parsedPattern parsed)
  expect "parsed expression signatures" exprTokens (tokens parsedExpr parsed)
  expect "renamed expression signatures" (Unwritten : exprTokens) (tokens renamedExpr renamed)
  expect "typechecked expression signatures" (Unwritten : exprTokens) (tokens checkedExpr checked)
  expect "renamed kind signatures" (kindTokens ++ patternTokens ++ explicitPatternTokens) (tokens renamedKind renamed)
  expect "kind signatures retained after typechecking" kindTokens (tokens renamedKind checked)
