module NatTransportFromSource (compileDeclaration, main) where

import Control.Monad (unless)
import Control.Monad.IO.Class (liftIO)
import qualified GHC
import GHC.Data.OsPath (unsafeEncodeUtf)
import GHC.Driver.Config.Diagnostic (initDiagOpts, initPrintConfig)
import GHC.Driver.Downsweep (SummariseResult(..), defaultSourceFileOptions, summariseSourceFile)
import GHC.Driver.Env (hscSetFlags, hsc_dflags, hsc_home_unit, hsc_logger)
import GHC.Driver.Errors (printOrThrowDiagnostics)
import GHC.Driver.Errors.Types (GhcMessage(GhcDriverMessage))
import GHC.Driver.NativeNatTransport (hscCompileNativeNatTransport)
import GHC.Driver.Session (defaultFatalMessager, defaultFlushOut)
import GHC.Types.SourceError (initSourceErrorContext, throwErrors)
import GHC.Types.SourceFile (HscSource(HsBootFile))
import GHC.Unit.Module.ModSummary (ms_hsc_src, ms_hspp_opts)
import System.Environment (getArgs)
import System.Exit (die, exitFailure)

main :: IO ()
main = GHC.defaultErrorHandler defaultFatalMessager defaultFlushOut $ do
  args <- getArgs
  case args of
    libdir : source : output : options -> GHC.runGhc (Just libdir) $
      GHC.handleSourceError report $ do
        (iface, object) <- compileDeclaration source output options
        liftIO (putStrLn iface >> putStrLn object)
    _ -> die "usage: nat-transport LIBDIR DECLARATION.hs-boot OUTPUT_DIR [GHC_FLAGS...]"
  where
    report err = GHC.printException err >> liftIO exitFailure

-- | Check just this signature-only file with normal package flags and publish
-- its opaque interface and native object to a fresh directory.
compileDeclaration :: FilePath -> FilePath -> [String] -> GHC.Ghc (FilePath, FilePath)
compileDeclaration source output options = do
  initial <- GHC.getSession
  let logger = hsc_logger initial
  (flags, extra, warnings) <- GHC.parseDynamicFlags logger (hsc_dflags initial) (map GHC.noLoc options)
  unless (null extra) $ liftIO (die ("unexpected arguments: " ++ unwords (map GHC.unLoc extra)))
  liftIO $ printOrThrowDiagnostics logger (initPrintConfig flags) (initDiagOpts flags)
    (GhcDriverMessage <$> warnings)
  GHC.setSessionDynFlags (flags { GHC.ghcMode = GHC.OneShot, GHC.ghcLink = GHC.NoLink })
  env <- GHC.getSession
  result <- liftIO $ summariseSourceFile env (hsc_home_unit env) defaultSourceFileOptions (unsafeEncodeUtf source)
  summary <- case result of
    SummariseFound s | ms_hsc_src s == HsBootFile -> pure s
    SummariseFound _ -> liftIO (die "expected a signature-only .hs-boot input")
    SummariseNotThere -> liftIO (die ("cannot find declaration: " ++ source))
    SummariseFailed errs -> liftIO $
      throwErrors (initSourceErrorContext (hsc_dflags env)) (GhcDriverMessage <$> errs)
  parsed <- GHC.parseModule summary
  checked <- GHC.typecheckModule GHC.StartAndKeepRunningTcMPlugins parsed
  let (tc, _) = GHC.tm_internals_ checked
  liftIO (hscCompileNativeNatTransport (hscSetFlags (ms_hspp_opts summary) env) summary tc output)
