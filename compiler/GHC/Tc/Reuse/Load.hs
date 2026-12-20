-- | Read and write the stored definitions of a module.
module GHC.Tc.Reuse.Load
  ( loadDefinitions, saveDefinitions
  ) where

import GHC.Prelude

import GHC.Driver.Backend (backendWritesFiles)
import GHC.Driver.DynFlags
import GHC.Driver.Env
import GHC.Iface.Load (WhereFrom(ImportBySystem), loadInterface)
import GHC.Iface.Recomp (oldIfaceWithoutSource)
import GHC.Tc.Reuse.File
import GHC.Tc.Reuse.Key (hashFlags)
import GHC.Tc.Reuse.State
import GHC.Tc.Types
import GHC.Tc.Utils.Monad
import GHC.Types.Name.Env (lookupNameEnv, mkNameEnv)
import GHC.Types.SourceFile (isHsBootOrSig)
import GHC.Unit.External (eps_PIT)
import GHC.Unit.Finder (InstalledFindResult(InstalledFound), findExactModule, runFinderM)
import GHC.Unit.Module
import GHC.Unit.Module.ModIface (ModIface_)
import GHC.Unit.Module.ModSummary (ModSummary, ms_hsc_src, ms_location, ms_mod)
import GHC.Utils.Fingerprint (Fingerprint)
import GHC.Utils.Outputable (text)

import Control.Monad (when)
import Data.Foldable (for_)
import Data.Maybe (isNothing)
import qualified Data.Set as Set
import System.Directory (doesFileExist)

-- | Find the definitions of the last compilation that have the same source now. The
-- type checker still compares what each check can see before it reuses a result.
-- See Note [When GHC can reuse a definition] in GHC.Tc.Reuse.State.
loadDefinitions :: ModSummary -> TcM ()
loadDefinitions summary = do
    env     <- getGblEnv
    hsc_env <- getTopEnv
    for_ (tcg_reuse env) $ \st -> do
      let file = definitionsFile (ms_location summary)
      source <- liftIO (sourceHashes st)
      exists <- liftIO (doesFileExist file)
      case source of
        Just hashes | exists, Just rest <- sh_rest hashes -> do
          old <- liftIO (oldIfaceWithoutSource hsc_env summary)
          key <- liftIO (maybe (pure Nothing) (moduleKey hsc_env summary rest) old)
          for_ key $ \k -> do
            (loaded, defs) <- liftIO (readDefinitions (hsc_NC hsc_env) file k)
            let now  = mkNameEnv [ (ds_name def, def) | def <- sh_definitions hashes ]
                same = [ def | def <- defs, Just source_now <- [lookupNameEnv now (st_name def)]
                             , ds_hash source_now == Just (st_source def)
                             , isNothing (st_layout def) || st_layout def == ds_layout source_now ]
            when (not (null same)) $ do
              -- A reused function does not load the interfaces that its check loaded.
              -- A missing interface leaves an empty one in the external package state,
              -- so look for the file first.
              for_ loaded $ \mod -> do
                found <- liftIO (runFinderExact hsc_env mod)
                when found $ () <$ initIfaceTcRn (loadInterface (text "stored definitions") mod ImportBySystem)
              liftIO (setStoredDefinitions st same)
        _ -> pure ()
  where
    runFinderExact hsc_env mod = do
      result <- runFinderM (findExactModule hsc_env (fst (getModuleInstantiation mod)) NotBoot)
      pure $ case result of { InstalledFound _ -> True; _ -> False }

-- | Write the definitions that this compilation can store, next to the interface.
saveDefinitions :: HscEnv -> ModSummary -> TcGblEnv -> ModIface_ phase -> IO ()
saveDefinitions hsc_env summary env iface = for_ (tcg_reuse env) $ \st -> do
    source <- sourceHashes st
    defs   <- newDefinitions st
    let writes_files = backendWritesFiles (backend (hsc_dflags hsc_env)) && not (isHsBootOrSig (ms_hsc_src summary))
    case source of
      Just hashes | writes_files, Just rest <- sh_rest hashes -> do
        key <- moduleKey hsc_env summary rest iface
        eps <- hscEPS hsc_env
        -- Not the interfaces of home modules. With -c, they are in the external package
        -- state, and the next compilation can have other home modules.
        let external mod = moduleUnitId mod `Set.notMember` hsc_all_home_unit_ids hsc_env
        for_ key $ \k -> writeDefinitions (definitionsFile (ms_location summary)) k
                           (filter external (moduleEnvKeys (eps_PIT eps))) defs
      _ -> pure ()

moduleKey :: HscEnv -> ModSummary -> Fingerprint -> ModIface_ phase -> IO (Maybe ModuleKey)
moduleKey hsc_env summary rest iface = case interfaceIdentity iface of
    Nothing       -> pure Nothing
    Just identity -> do
      compiler <- compilerIdentity
      pure $ Just ModuleKey { mk_compiler = compiler, mk_module = ms_mod summary, mk_interface = identity
                            , mk_flags = hashFlags (hsc_dflags hsc_env), mk_rest = rest }
