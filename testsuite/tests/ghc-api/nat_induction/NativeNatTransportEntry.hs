module Main (main) where

import Control.Exception (try)
import Control.Monad (unless)
import Control.Monad.IO.Class (liftIO)
import Data.List (isInfixOf)
import qualified Data.Set as Set
import qualified GHC
import GHC.Driver.Backend (ncgBackend)
import GHC.Driver.Env (hscSetFlags, hsc_logger)
import GHC.Driver.NativeNatTransport (hscGenNativeNatTransportHardCode)
import GHC.Driver.Session (DynFlags(..), updOptLevel)
import GHC.Tc.Types (TcGblEnv(tcg_type_env))
import GHC.Types.ForeignStubs (ForeignStubs(NoStubs))
import GHC.Types.HpcInfo (emptyHpcInfo)
import GHC.Types.Name (getOccString)
import GHC.Types.TypeEnv (lookupTypeEnv)
import GHC.Unit.Module.ModGuts (CgGuts(..))
import GHC.Unit.Module.ModSummary (ms_hsc_src, ms_location, ms_mod)
import GHC.Types.SourceFile (HscSource(HsBootFile))
import GHC.Utils.Panic (GhcException(ProgramError))
import System.Directory (doesFileExist)
import System.Environment (getArgs)
import System.Exit (die)

main :: IO ()
main = getArgs >>= \args -> case args of
  [libdir] -> GHC.runGhc (Just libdir) run
  _ -> die "usage: NativeNatTransportEntry LIBDIR"

run :: GHC.Ghc ()
run = do
  initial <- GHC.getSession
  flags <- GHC.getSessionDynFlags
  (configured, extra, _) <- GHC.parseDynamicFlags (hsc_logger initial) flags
    (map GHC.noLoc ["-package-env", "-", "-no-user-package-db", "-fno-code"])
  unless (null extra) $ liftIO (die "unexpected driver flags")
  GHC.setSessionDynFlags configured
  seed <- GHC.guessTarget "NativeNatSchema.hs" Nothing Nothing
  GHC.setTargets [seed]
  loaded <- GHC.load GHC.LoadAllTargets
  case loaded of
    GHC.Succeeded -> pure ()
    GHC.Failed -> liftIO (die "schema module did not load")
  root <- GHC.guessTarget "NativeNatTransportGraph.hs" Nothing Nothing
  GHC.setTargets [seed, root]
  summaries <- GHC.mgModSummaries <$> GHC.depanal [] True
  summary <- case [ms | ms <- summaries, ms_hsc_src ms == HsBootFile] of
    [ms] -> pure ms
    _ -> liftIO (die "did not find exactly one signature-only module")
  parsed <- GHC.parseModule summary
  checked <- GHC.typecheckModule GHC.StartAndKeepRunningTcMPlugins parsed
  env <- GHC.getSession
  effective <- GHC.getSessionDynFlags
  let modl = ms_mod summary
      lookupDecl label = do
        let actual = [n | n <- GHC.modInfoExports (GHC.moduleInfo checked), getOccString n == label]
            types = tcg_type_env (fst (GHC.tm_internals_ checked))
        case [i | n <- actual, Just (GHC.AnId i) <- [lookupTypeEnv types n]] of
          [i] -> pure i
          _ -> die ("missing public Id for " ++ label)
      guts = CgGuts
        { cg_module = modl, cg_tycons = [], cg_binds = [], cg_ccs = []
        , cg_foreign = NoStubs, cg_foreign_files = [], cg_dep_pkgs = Set.empty
        , cg_modBreaks = Nothing, cg_spt_entries = [], cg_hpc_info = emptyHpcInfo
        , cg_has_dep_constructs = False }
      ncg = hscSetFlags (effective { backend = ncgBackend }) env
      generate with = hscGenNativeNatTransportHardCode with guts (ms_location summary)
  liftIO $ do
    transport <- lookupDecl "transport"
    copy <- lookupDecl "transportCopy"
    positive (generate ncg "transport.s" transport) "transport.s" "transport_info"
    positive (generate ncg "copy.s" copy) "copy.s" "transportCopy_info"
    rejectDecl lookupDecl (generate ncg) "programmatic" "expected specified logical Nat and programmatic element binders"
    rejectDecl lookupDecl (generate ncg) "wrongStep" "invalid nominal Nat induction premise"
    rejectDecl lookupDecl (generate ncg) "nonfinite" "expected a common finite base reduct"
    reject (generate env "no-code.s" transport) "no-code.s" "unsupported producer mode"
    let optimized = hscSetFlags (updOptLevel 2 (effective { backend = ncgBackend })) env
    reject (generate optimized "optimized.s" transport) "optimized.s" "unsupported producer mode"

positive :: IO a -> FilePath -> String -> IO ()
positive compile path symbol = do
  _ <- compile
  asm <- readFile path
  unless (symbol `isInfixOf` asm && not ("error_closure" `isInfixOf` asm)) $
    die "missing the body-free native entry"
  putStrLn ("PASS native entry " ++ symbol)

rejectDecl :: (String -> IO a) -> (FilePath -> a -> IO b) -> String -> String -> IO ()
rejectDecl lookupDecl emit label message = do
  decl <- lookupDecl label
  let output = label ++ ".s"
  reject (emit output decl) output message

reject :: IO a -> FilePath -> String -> IO ()
reject action output message = do
  result <- try (action >> pure ())
  leftover <- doesFileExist output
  case result of
    Left (ProgramError actual) | message `isInfixOf` actual && not leftover ->
      putStrLn ("REJECT " ++ output ++ " | " ++ message)
    _ -> die ("expected a checked refusal without assembly for " ++ output)
