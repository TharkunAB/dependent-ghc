-- | Make and check definition stamps. See Note [Definition stamps] in
-- GHC.Iface.DefinitionStamp.
--
-- Stamps LIBDIR stamp FILE USE...  write the stamps of some uses to FILE
-- Stamps LIBDIR check FILE [USE...]  check these uses, or all stamps
-- Stamps LIBDIR store FILE M       add the stamps to the interface of M
-- Stamps LIBDIR stored M           print the stamps in the interface of M
-- Stamps LIBDIR interpreted M FILE USE...  load M for the interpreter, check the
--                                  uses against FILE, then stamp and check them
--                                  again in the same session
--
-- A use is d:M.name (the declaration) or b:M.name (with the body). A name with a
-- capital letter is in the type namespace, and 'name is a constructor.
module Main (main) where

import Control.Monad.IO.Class (liftIO)
import Data.Char (isUpper)
import GHC
import GHC.Driver.Env
import GHC.Driver.Session (targetProfile)
import GHC.Iface.Binary
import GHC.Iface.DefinitionStamp
import GHC.Iface.Env (lookupNameCache)
import GHC.Iface.Load (readIface, writeIface)
import GHC.Types.Name
import GHC.Types.TypeEnv (emptyTypeEnv)
import GHC.Unit.Home (mkHomeModule)
import GHC.Unit.Module.ModIface (mi_ext_fields, set_mi_ext_fields)
import GHC.Utils.Binary (readBinMem, writeBinMem, openBinMem)
import GHC.Utils.Outputable (ppr, showSDocUnsafe)
import qualified GHC.Data.Maybe as Maybe
import GHC.Driver.Backend (interpreterBackend)
import System.Environment (getArgs)

main :: IO ()
main = do
  libdir : command <- getArgs
  runGhc (Just libdir) $ do
    flags <- getSessionDynFlags
    case command of
      "interpreted" : m : _ -> do
        setSessionDynFlags flags {ghcMode = CompManager, ghcLink = LinkInMemory, backend = interpreterBackend}
        target <- guessTarget m Nothing Nothing
        setTargets [target]
        load LoadAllTargets >>= \case
          Failed -> liftIO (fail "the interpreter does not load the modules")
          Succeeded -> pure ()
      _ -> setSessionDynFlags flags {ghcMode = OneShot}
    env <- getSession
    let home = mkHomeModule (hsc_home_unit env) . mkModuleName
        name spec = case break (== '.') spec of
          (m, _ : '\'' : con) -> lookupNameCache (hsc_NC env) (home m) (mkDataOcc con)
          (m, _ : occ@(c : _)) | isUpper c || ':' `elem` occ -> lookupNameCache (hsc_NC env) (home m) (mkTcOcc occ)
                               | otherwise -> lookupNameCache (hsc_NC env) (home m) (mkVarOcc occ)
          _ -> fail ("not a name: " ++ spec)
        use ('d' : ':' : spec) = (,DeclarationUse) <$> name spec
        use ('b' : ':' : spec) = (,BodyUse) <$> name spec
        use spec = fail ("not a use: " ++ spec)
        shown = showSDocUnsafe . ppr
        readStamps file = readBinMem file >>= getWithUserData (hsc_NC env)
        reason c = shown (dc_changed c) ++ case dc_reason c of
          DefinitionMissing -> " is missing"
          DefinitionChanged -> " has changed"
          DefinitionUnstamped -> " has no stamp"
        check stamps [] = changedStamp env stamps >>= putStrLn . maybe "up to date" reason
        check stamps uses = do
          listed <- mapM use uses
          changedDefinition env stamps listed >>= putStrLn . maybe "up to date" (\(n, c) -> shown n ++ ": " ++ reason c)
        stamp uses done = do
          listed <- mapM use uses
          stampDefinitions env (home "Own") emptyTypeEnv listed >>= \case
            Left bad -> putStrLn ("no stamp for " ++ shown bad)
            Right result -> done result
    liftIO $ case command of
      "stamp" : file : uses -> stamp uses $ \result -> do
        putStrLn ("stamps: " ++ unwords (map shown (stampedNames (sd_stamps result))))
        if null (sd_own result) then pure () else putStrLn ("own: " ++ unwords (map shown (sd_own result)))
        bh <- openBinMem 4096
        putWithUserData QuietBinIFace NormalCompression bh (sd_stamps result)
        writeBinMem bh file
      "check" : file : uses -> readStamps file >>= \stamps -> check stamps uses
      "interpreted" : _ : file : uses -> do
        readStamps file >>= \stamps -> check stamps uses
        stamp uses (\result -> check (sd_stamps result) uses)
      ["store", file, m] -> do
        stamps <- readStamps file
        let hi = m ++ ".hi"
            dflags = hsc_dflags env
        readIface (hsc_hooks env) (hsc_logger env) dflags (hsc_NC env) (home m) hi >>= \case
          Maybe.Failed _ -> fail ("no interface: " ++ m)
          Maybe.Succeeded iface -> do
            fields <- writeDefinitionStamps stamps (mi_ext_fields iface)
            writeIface (hsc_logger env) (targetProfile dflags) NormalCompression hi (set_mi_ext_fields fields iface)
      ["stored", m] ->
        loadDefinitionStamps env (home m) >>= \case
          Nothing -> putStrLn "no interface"
          Just stamps -> putStrLn ("stored: " ++ unwords (map shown (stampedNames stamps)))
      _ -> fail "bad arguments"
