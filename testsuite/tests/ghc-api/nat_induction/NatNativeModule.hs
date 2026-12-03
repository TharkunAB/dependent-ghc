module Main (main) where

import Control.Monad (unless)
import Control.Monad.IO.Class (liftIO)
import qualified GHC
import GHC.Driver.Backend (ncgBackend)
import GHC.Driver.Env (HscEnv(hsc_NC, hsc_logger), hscSetFlags)
import GHC.Driver.NativeNatTransport (hscCompileNativeNatTransport)
import GHC.Driver.Session (DynFlags(backend), targetProfile, updOptLevel)
import GHC.Iface.Binary (CheckHiWay(CheckHiWay), TraceBinIFace(QuietBinIFace), readBinIface)
import GHC.Iface.Syntax (IfaceDecl(..), IfaceIdDetails(IfWithheldBodyId))
import GHC.Types.Avail (availNames)
import GHC.Types.Name (getOccString, nameModule_maybe)
import GHC.Types.SourceFile (HscSource(HsBootFile, HsSrcFile))
import GHC.Types.Totality (TotalityInfo(TotalityUnchecked))
import GHC.Unit.Module.Deps (Usage(UsagePackageModule, usg_mod, usg_mod_hash))
import GHC.Unit.Module.ModIface (mi_decls, mi_exports, mi_hsc_src, mi_mod_hash, mi_module,
                                 mi_rules, mi_simplified_core, mi_usages)
import GHC.Unit.Module.ModSummary (ms_hsc_src)
import GHC.Unit.Types (moduleName, moduleNameString, moduleUnitId, unitIdString)
import System.Environment (getArgs)
import System.Exit (die)

main :: IO ()
main = getArgs >>= \args -> case args of
  [libdir, db, declarationDir, opt, output] ->
    GHC.runGhc (Just libdir) (build db declarationDir opt output)
  _ -> die "usage: NatNativeModule LIBDIR DB DECLARATION_DIR (0 | 2 | fail-assembler) OUTPUT"

build :: FilePath -> FilePath -> String -> FilePath -> GHC.Ghc ()
build db declarationDir mode output = do
  initial <- GHC.getSession
  flags <- GHC.getSessionDynFlags
  let args = ["-package-env", "-", "-no-user-package-db", "-package-db", db,
              "-package-id", "nat-schema-1", "-fno-code", "-no-link", "-i", "-i" ++ declarationDir,
              "-this-unit-id", "nat-native-1", "-dcore-lint"] ++ assemblyArgs
      (opt, assemblyArgs) = case mode of
        "fail-assembler" -> (0, ["-pgma", "/bin/false"])
        _ -> (read mode, [])
  (configured, extra, _) <- GHC.parseDynamicFlags (hsc_logger initial) flags (map GHC.noLoc args)
  unless (null extra) $ liftIO (die "unexpected producer flags")
  GHC.setSessionDynFlags configured
  root <- GHC.guessTarget (declarationDir ++ "/NativeNatProviderGraph.hs") Nothing Nothing
  GHC.setTargets [root]
  summaries <- GHC.mgModSummaries <$> GHC.depanal [] True
  summary <- case [ms | ms <- summaries, ms_hsc_src ms == HsBootFile] of
    [ms] -> pure ms
    _ -> liftIO (die "expected one signature-only module")
  parsed <- GHC.parseModule summary
  checked <- GHC.typecheckModule GHC.StartAndKeepRunningTcMPlugins parsed
  env <- GHC.getSession
  effective <- GHC.getSessionDynFlags
  let (tc, _) = GHC.tm_internals_ checked
      nativeFlags = updOptLevel opt (effective { backend = ncgBackend })
  liftIO $ do
    (iface, _) <- hscCompileNativeNatTransport (hscSetFlags nativeFlags env) summary tc output
    result <- readBinIface (targetProfile nativeFlags) (hsc_NC env) CheckHiWay QuietBinIFace iface
    let modl = mi_module result
    unless (mi_hsc_src result == HsSrcFile && unitIdString (moduleUnitId modl) == "nat-native-1"
            && null (mi_rules result) && null (mi_simplified_core result)) $
      die "expected a normal opaque provider interface"
    case (concatMap availNames (mi_exports result), mi_decls result) of
      ([name], [(_, IfaceId { ifName = owner, ifIdDetails = IfWithheldBodyId,
                            ifIdInfo = [], ifIdTotality = TotalityUnchecked,
                            ifIdSourceProofRules = [] })])
        | owner == name, nameModule_maybe owner == Just modl, getOccString name == "transport" ->
            pure ()
      _ -> die "expected the exported transport and empty optimization/proof metadata"
    case [fp | UsagePackageModule { usg_mod = dependency, usg_mod_hash = fp } <- maybe [] id (mi_usages result)
             , moduleNameString (moduleName dependency) == "NativeNatSchema"
             , unitIdString (moduleUnitId dependency) == "nat-schema-1"] of
      [fingerprint] -> do
        putStrLn ("normal native provider has a schema usage and ABI: " ++ show fingerprint ++ " " ++ show (mi_mod_hash result))
      _ -> die "expected the schema's package-module usage fingerprint"
