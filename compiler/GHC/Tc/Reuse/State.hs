-- | The state of one module for -freuse-definitions.
module GHC.Tc.Reuse.State
  ( ReuseState, newReuseState
  , addGroupEvidence, takeGroupEvidence
  , setFamInstModules, countedFamInsts
  ) where

import GHC.Prelude

import GHC.Core.Coercion.Axiom (coAxiomName)
import GHC.Core.FamInstEnv
import GHC.Data.Bag (Bag, emptyBag, unionBags)
import GHC.Driver.DynFlags
import qualified GHC.LanguageExtensions as LangExt
import GHC.Platform.Ways (Way(WayProf), hasWay)
import GHC.Tc.Types.Evidence (EvBind)
import GHC.Types.Name (Name, nameModule_maybe)
import GHC.Types.SourceFile (HscSource(..))
import GHC.Unit.Module (Module, ModuleSet, elemModuleSet, emptyModuleSet, mkModuleSet)
import GHC.Unit.Types (isInteractiveModule)

import Data.IORef

{- Note [Family instances that count for a reused definition]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The external package state has the family instances of all interfaces that GHC
loaded in this session. With -freuse-definitions, GHC also loads the interfaces that
the last compilation needed. If a definition has changed, one of them can be a module
that is not below this one any more. An instance of that module could reduce a type,
and GHC would accept a program that a new build refuses.

So with the flag, only an instance of a module in 'imp_finsts' counts. This list is
transitive. 'countedFamInsts' keeps the result. GHC only adds to the external package
state, so the number of its instances tells if the result is still valid.

Rules have a similar restriction, also without the flag. See
Note [Rules that count for a module] in GHC.Iface.RuleScope.
-}

-- | The state of one module. A module where GHC can never reuse a definition has none.
data ReuseState = ReuseState
  { rs_fam_modules :: !(IORef ModuleSet)            -- ^ The modules of 'imp_finsts'.
  , rs_fam_insts   :: !(IORef (Int, FamInstEnv))
    -- ^ The external instances that count, with the number of all external instances.
  , rs_evidence    :: !(IORef (Bag EvBind))
    -- ^ The evidence of the groups that GHC solved, until 'tcTopBinds' takes it.
  }

-- | Make the state, if the flags and the kind of the module allow a reuse. The
-- second argument tells if there are plugins: GHC does not know what they read.
newReuseState :: DynFlags -> Bool -> HscSource -> Module -> IO (Maybe ReuseState)
newReuseState dflags has_plugins hsc_src this_mod
  | not (gopt Opt_ReuseDefinitions dflags) = pure Nothing
  | allowed   = Just <$> (ReuseState <$> newIORef emptyModuleSet <*> newIORef (-1, emptyFamInstEnv) <*> newIORef emptyBag)
  | otherwise = pure Nothing
  where
    allowed = hsc_src == HsSrcFile
      && not (isInteractiveModule this_mod)
      && not has_plugins
      && not (xopt LangExt.TemplateHaskell dflags)
      && not (ways dflags `hasWay` WayProf) && debugLevel dflags == 0
      && not (any (`gopt` dflags)
               [ Opt_Hpc, Opt_WriteHie, Opt_InsertBreakpoints
               , Opt_DeferTypeErrors, Opt_DeferTypedHoles, Opt_DeferOutOfScopeVariables ])

-- | Keep the evidence of a group. See Note [Solving the constraints of a group with
-- the group] in GHC.Tc.Gen.Bind.
addGroupEvidence :: ReuseState -> Bag EvBind -> IO ()
addGroupEvidence st evs = modifyIORef' (rs_evidence st) (`unionBags` evs)

-- | Take the evidence that was kept since the last call.
takeGroupEvidence :: Maybe ReuseState -> IO (Bag EvBind)
takeGroupEvidence Nothing   = pure emptyBag
takeGroupEvidence (Just st) = do
  evs <- readIORef (rs_evidence st)
  writeIORef (rs_evidence st) emptyBag
  pure evs

-- | Set the modules whose family instances count.
setFamInstModules :: Maybe ReuseState -> [Module] -> IO ()
setFamInstModules Nothing   _    = pure ()
setFamInstModules (Just st) mods = do
  writeIORef (rs_fam_modules st) (mkModuleSet mods)
  writeIORef (rs_fam_insts st) (-1, emptyFamInstEnv)

-- | The external family instances that count for the module. Without the state, all.
-- See Note [Family instances that count for a reused definition].
countedFamInsts :: Maybe ReuseState -> FamInstEnv -> IO FamInstEnv
countedFamInsts Nothing   env = pure env
countedFamInsts (Just st) env = do
  (size, counted) <- readIORef (rs_fam_insts st)
  if size == famInstEnvSize env then pure counted else do
    mods <- readIORef (rs_fam_modules st)
    let counts inst = maybe True (`elemModuleSet` mods) (nameModule_maybe (famInstName inst))
        counted' = extendFamInstEnvList emptyFamInstEnv (filter counts (famInstEnvElts env))
    writeIORef (rs_fam_insts st) (famInstEnvSize env, counted')
    pure counted'

famInstName :: FamInst -> Name
famInstName = coAxiomName . famInstAxiom
