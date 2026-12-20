{-# LANGUAGE MagicHash #-}
-- | Check one definition and find what belongs to it.
module GHC.Tc.Reuse.Group
  ( recordSource, checkAlone
  , dumpDefinitionReuse
  ) where

import GHC.Prelude

import GHC.Data.Bag (lengthBag)
import GHC.Driver.Flags (DumpFlag(Opt_D_dump_reused_definitions))
import GHC.Hs (GhcPs, GhcRn, HsGroup, LIE)
import GHC.Tc.Reuse.GroupHash (hashSource)
import GHC.Tc.Reuse.State
import GHC.Tc.Types
import GHC.Tc.Utils.Monad
import GHC.Types.Error (getMessages)
import GHC.Types.Name.Env (emptyNameEnv, lookupNameEnv, mkNameEnv)
import GHC.Types.Name.Set (emptyNameSet, unionNameSet)
import GHC.Types.Var.Env (emptyVarEnv)
import GHC.Unit.Module.Env (installedModuleEnvElts)
import GHC.Utils.Logger (DumpFormat(FormatText))
import GHC.Utils.Outputable

import Control.Monad (when)
import Data.Foldable (for_)
import qualified Data.Map.Strict as Map
import Data.Maybe (isNothing)
import GHC.Exts (isTrue#, reallyUnsafePtrEquality#)

{- Note [Checking a definition alone]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
'SourceCheckState' collects facts for the whole module. To store the result of one
definition, GHC must know which facts belong to it. So 'checkAlone' gives the check
a state of its own:

* The sets of uses start empty, so they hold the uses of this definition afterwards.
  Then GHC adds them to the sets of the module.
* The caches start empty. With a result from a cache, GHC does not add the use to the
  sets again, so this definition would miss a use that an earlier one has. Afterwards
  GHC takes the caches of the module again. They are still valid, because they only
  save work.
* All other fields stay. If the check changes one of them, GHC does not store the
  result ('so_unclassified'). This compares pointers, so it can say "changed" without
  a reason, but it never misses a change. A new field in 'SourceCheckState' must get
  a place in 'alone', 'merged' or 'unclassified_changed'.

GHC does the same for 'tcg_synth_type_state': a family that the check makes has a name
that can depend on other definitions, see Note [Names of synthesized families] in
GHC.Tc.Gen.HsType.

If the check fails, GHC still adds the uses to the module.
-}

-- | Hash the renamed source of the module, if GHC can reuse definitions in it. A
-- boot file below the module can stand for definitions that change later.
-- See Note [When GHC can reuse a definition] in GHC.Tc.Reuse.State.
recordSource :: Bool -> Maybe [LIE GhcPs] -> HsGroup GhcRn -> TcM ()
recordSource has_header exports group = do
    env <- getGblEnv
    let no_boot = case tcg_self_boot env of
          NoSelfBoot -> null (installedModuleEnvElts (imp_boot_mods (tcg_imports env)))
          SelfBoot{} -> False
    for_ (tcg_reuse env) $ \st -> when no_boot $ liftIO $
      setSourceHashes st =<< hashSource (tcg_semantic_mod env) has_header exports (tcg_rn_imports env) group

-- | Say for each function with a signature if GHC can store its result, or why not.
dumpDefinitionReuse :: TcM ()
dumpDefinitionReuse = do
    env <- getGblEnv
    source  <- liftIO (maybe (pure Nothing) sourceHashes (tcg_reuse env))
    checked <- liftIO (maybe (pure []) checkedDefinitions (tcg_reuse env))
    let found = mkNameEnv [ (cd_name def, def) | def <- checked ]
        line def = ppr (ds_name def) <> colon <+> case reason def (lookupNameEnv found (ds_name def)) of
          Just why -> text "not stored:" <+> text why
          Nothing  -> text "can be stored, reaches" <+> speakNOf (ds_reaches def) (text "other function")
        reason def mb_checked
          | isNothing (ds_hash def) = Just "its source has no hash"
          | otherwise = case mb_checked of
              Nothing -> Just "GHC does not check it alone"
              Just c | not (cd_solved c)            -> Just "a constraint is open after its check"
                     | not (cd_silent c)            -> Just "it gave a message"
                     | so_unclassified (cd_uses c)  -> Just "its check changed other state of the module"
                     | otherwise                    -> Nothing
    dumpOptTcRn Opt_D_dump_reused_definitions "Reuse of definitions" FormatText $ case source of
      Just hashes | Nothing <- sh_rest hashes -> text "No reuse: a declaration has no hash"
                  | otherwise                 -> vcat (map line (sh_definitions hashes))
      Nothing -> text "No reuse in this module"

-- | Run the check of a definition with its own state. Return what it used, with a mark
-- if it changed something that GHC cannot store, and if it gave no message.
-- See Note [Checking a definition alone].
checkAlone :: TcM a -> TcM (a, SourceUses, Bool)
checkAlone check = do
    env <- getGblEnv
    let source_ref = tcg_source_check env
        synth_ref  = tcg_synth_type_state env
    before       <- readTcRef source_ref
    synth_before <- readTcRef synth_ref
    messages     <- message_count
    writeTcRef source_ref (alone before)
    outcome     <- tryM check
    after       <- readTcRef source_ref
    synth_after <- readTcRef synth_ref
    silent      <- (== messages) <$> message_count
    writeTcRef source_ref (merged before after)
    case outcome of
      Left _       -> failM
      Right result -> pure (result, SourceUses
        { so_tables = scs_table_uses after, so_evaluated = scs_evaluated_uses after
        , so_bodies = scs_read_bodies after, so_type_heads = scs_type_heads after
        , so_rule_modules = Map.keys (scs_home_rule_deps after)
        , so_unclassified = unclassified_changed (alone before) after || not (same synth_before synth_after) }, silent)
  where
    message_count = fmap (lengthBag . getMessages) . readTcRef =<< getErrsVar

-- | The state for the check of one definition.
alone :: SourceCheckState -> SourceCheckState
alone scs = scs
    { scs_table_uses = emptyNameSet, scs_evaluated_uses = emptyNameSet, scs_read_bodies = emptyNameSet
    , scs_type_heads = emptyNameSet, scs_home_rule_deps = Map.empty
    , scs_closed_eval_cache = Map.empty, scs_type_eval_bodies = Map.empty, scs_open_eval_ifaces = Map.empty
    , scs_open_eval_defs = emptyVarEnv
    , scs_checked_source_uses = ((0, 0), emptyNameEnv), scs_checked_family_uses = ((0, 0), emptyNameEnv) }

-- | The state of the module after the check.
merged :: SourceCheckState -> SourceCheckState -> SourceCheckState
merged before after = after
    { scs_table_uses = both scs_table_uses, scs_evaluated_uses = both scs_evaluated_uses
    , scs_read_bodies = both scs_read_bodies, scs_type_heads = both scs_type_heads
    , scs_home_rule_deps = Map.union (scs_home_rule_deps after) (scs_home_rule_deps before)
    , scs_closed_eval_cache = scs_closed_eval_cache before, scs_type_eval_bodies = scs_type_eval_bodies before
    , scs_open_eval_ifaces = scs_open_eval_ifaces before, scs_open_eval_defs = scs_open_eval_defs before
    , scs_checked_source_uses = scs_checked_source_uses before
    , scs_checked_family_uses = scs_checked_family_uses before }
  where
    both field = field before `unionNameSet` field after

-- | Did the check change a field that GHC cannot store? The fields that are not here
-- are in 'alone', or they only keep which rules count ('scs_asked_rules',
-- 'scs_visible_rules', 'scs_unloaded_heads'), and the key of the module has those.
unclassified_changed :: SourceCheckState -> SourceCheckState -> Bool
unclassified_changed before after =
    changed scs_closed_eval_units || changed scs_rule_uses || changed scs_optional_uses
    || changed scs_closed_reach || changed scs_logical_rule_uses || changed scs_logical_bodies
    || changed scs_discarded
    || not (Map.null (scs_closed_eval_cache after))   -- a type ran compiled code
  where
    changed :: (SourceCheckState -> a) -> Bool
    changed field = not (same (field before) (field after))

-- | Are two values the same object? Both are evaluated, because the fields are strict.
same :: a -> a -> Bool
same !x !y = isTrue# (reallyUnsafePtrEquality# x y)
