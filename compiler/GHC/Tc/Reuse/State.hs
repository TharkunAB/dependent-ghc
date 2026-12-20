-- | The state of one module for -freuse-definitions.
module GHC.Tc.Reuse.State
  ( ReuseState, newReuseState
  , addGroupEvidence, takeGroupEvidence
  , Questions(..), recordQuestions
  , askGlobal, askInstances, askUnrecorded
  , SourceUses(..), CheckedDefinition(..), addCheckedDefinition, checkedDefinitions
  , setFamInstModules, countedFamInsts
  ) where

import GHC.Prelude

import GHC.Core.Class (Class)
import GHC.Core.Coercion.Axiom (coAxiomName)
import GHC.Core.FamInstEnv
import GHC.Core.TyCo.Rep (Type)
import GHC.Data.Bag (Bag, emptyBag, unionBags)
import GHC.Driver.DynFlags
import qualified GHC.LanguageExtensions as LangExt
import GHC.Platform.Ways (Way(WayProf), hasWay)
import GHC.Tc.Types.Evidence (EvBind)
import GHC.Types.Name (Name, nameModule_maybe)
import GHC.Types.Name.Set (NameSet, emptyNameSet, extendNameSet, unionNameSet)
import GHC.Types.SourceFile (HscSource(..))
import GHC.Unit.Module (Module, ModuleSet, elemModuleSet, emptyModuleSet, mkModuleSet)
import GHC.Unit.Types (isInteractiveModule)

import Control.Monad.IO.Class (MonadIO(..))
import Data.IORef
import Data.Maybe (fromMaybe)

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
  , rs_questions   :: !(IORef (Maybe Questions))
    -- ^ The questions of the group that GHC checks now, if it checks one.
  , rs_checked     :: !(IORef [CheckedDefinition])
    -- ^ The definitions that GHC checked alone, the last one first.
  }

-- | Make the state, if the flags and the kind of the module allow a reuse. The
-- second argument tells if there are plugins: GHC does not know what they read.
newReuseState :: DynFlags -> Bool -> HscSource -> Module -> IO (Maybe ReuseState)
newReuseState dflags has_plugins hsc_src this_mod
  | not (gopt Opt_ReuseDefinitions dflags) = pure Nothing
  | allowed   = Just <$> (ReuseState <$> newIORef emptyModuleSet <*> newIORef (-1, emptyFamInstEnv) <*> newIORef emptyBag <*> newIORef Nothing <*> newIORef [])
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

{- Note [Recording the questions of a definition]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The check of a definition depends on its source and on the answers to its questions:
what is the declaration of this name, which instances match these types, and so on.
GHC can reuse the result if the source is the same and each question still has the
same answer. So it must record each question. A question that nobody records lets GHC
reuse a wrong result, and that can be a false proof.

* 'askGlobal' is in front of the type environment and of the interfaces, so also in
  front of their caches. It records names of this module and of other modules.
* 'askInstances' records a class constraint that the solver looks up, also one without
  a match. Its answer must cover the instances that only unify.
* Other code takes the whole instance environment and asks it directly. GHC cannot
  see the question then. So 'GHC.Tc.Utils.Env.tcGetInstEnvs' calls 'askUnrecorded',
  and GHC does not store the result of such a check. A new reader of the environment
  can only cost a reuse.
* The questions about tables and bodies are in 'SourceCheckState' already. The check
  of a group starts with empty sets and caches there, because a cache answers a
  question that an earlier group asked, and then nobody records it.

GHC records more than it needs: also the questions of an attempt that fails, because
it could succeed with another answer.
-}

-- | What the check of one definition asked for.
data Questions = Questions
  { qs_globals   :: !NameSet            -- ^ The names whose declaration it read.
  , qs_instances :: ![(Class, [Type])]  -- ^ The class constraints that it looked up.
  , qs_unrecorded :: !Bool              -- ^ It asked something else. Do not store the result.
  }

noQuestions :: Questions
noQuestions = Questions emptyNameSet [] False

-- | What the check of one definition used, from 'SourceCheckState'.
-- See Note [Checking a definition alone] in GHC.Tc.Reuse.Group.
data SourceUses = SourceUses
  { so_tables, so_evaluated, so_bodies, so_type_heads :: !NameSet
  , so_rule_modules :: ![Module]
  , so_unclassified :: !Bool   -- ^ It changed something that GHC cannot store.
  }

-- | A definition that GHC checked alone.
data CheckedDefinition = CheckedDefinition
  { cd_name      :: !Name
  , cd_questions :: !Questions
  , cd_uses      :: !SourceUses
  , cd_evidence  :: !(Bag EvBind)
  , cd_solved    :: !Bool   -- ^ GHC solved all its constraints with it.
  }

addCheckedDefinition :: ReuseState -> CheckedDefinition -> IO ()
addCheckedDefinition st def = modifyIORef' (rs_checked st) (def :)

-- | The definitions that GHC checked alone, in the order of the checks.
checkedDefinitions :: ReuseState -> IO [CheckedDefinition]
checkedDefinitions st = reverse <$> readIORef (rs_checked st)

-- | Run the check of a definition and record its questions. A check inside another
-- one adds its questions to the outer one.
recordQuestions :: MonadIO m => ReuseState -> m a -> m (a, Questions)
recordQuestions st check = do
  outer <- liftIO (readIORef ref)
  liftIO (writeIORef ref (Just noQuestions))
  result <- check
  asked <- fromMaybe noQuestions <$> liftIO (readIORef ref)
  liftIO (writeIORef ref (add asked <$> outer))
  pure (result, asked)
  where
    ref = rs_questions st
    add (Questions g i u) (Questions g' i' u') = Questions (g `unionNameSet` g') (i ++ i') (u || u')

-- | Record that the check read the declaration of a name.
askGlobal :: MonadIO m => Maybe ReuseState -> Name -> m ()
askGlobal Nothing   _    = pure ()
askGlobal (Just st) name = liftIO $ modifyIORef' (rs_questions st) $
  fmap (\qs -> qs { qs_globals = extendNameSet (qs_globals qs) name })

-- | Record that the check looked for the instances of a class at some types.
askInstances :: MonadIO m => Maybe ReuseState -> Class -> [Type] -> m ()
askInstances Nothing   _   _   = pure ()
askInstances (Just st) cls tys = liftIO $ modifyIORef' (rs_questions st) $
  fmap (\qs -> qs { qs_instances = (cls, tys) : qs_instances qs })

-- | Record that the check can ask something that GHC does not see.
askUnrecorded :: MonadIO m => Maybe ReuseState -> m ()
askUnrecorded Nothing   = pure ()
askUnrecorded (Just st) = liftIO $ modifyIORef' (rs_questions st) (fmap (\qs -> qs { qs_unrecorded = True }))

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
