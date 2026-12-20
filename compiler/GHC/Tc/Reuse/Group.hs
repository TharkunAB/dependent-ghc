{-# LANGUAGE MagicHash #-}
-- | Check one definition so that its result depends only on its questions.
module GHC.Tc.Reuse.Group
  ( checkAlone
  ) where

import GHC.Prelude

import GHC.Tc.Reuse.State
import GHC.Tc.Types
import GHC.Tc.Utils.Monad
import GHC.Types.Name.Env (emptyNameEnv)
import GHC.Types.Name.Set (emptyNameSet, unionNameSet)
import GHC.Types.Var.Env (emptyVarEnv)

import qualified Data.Map.Strict as Map
import GHC.Exts (isTrue#, reallyUnsafePtrEquality#)

{- Note [Checking a definition alone]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
'SourceCheckState' collects facts for the whole module. To store the result of one
definition, GHC must know which facts belong to it. So 'checkAlone' gives the check
a state of its own:

* The sets of uses start empty, so they hold the uses of this definition afterwards.
  Then GHC adds them to the sets of the module.
* The caches start empty. A cache answers a question that an earlier definition
  asked, and this definition would not record it. Afterwards GHC takes the caches of
  the module again. They are still valid, because they only save work.
* All other fields stay. If the check changes one of them, GHC does not store the
  result ('so_unclassified'). This compares pointers, so it can say "changed" without
  a reason, but it never misses a change. A new field in 'SourceCheckState' must get
  a place in 'alone', 'merged' or 'unclassified_changed'.

GHC does the same for 'tcg_synth_type_state': a family that the check makes has a name
that can depend on other definitions, see Note [Names of synthesized families] in
GHC.Tc.Gen.HsType.

If the check fails, GHC still adds the uses to the module.
-}

-- | Run the check of a definition with its own state. Return what it asked, what it
-- used, and if it changed something that GHC cannot store.
-- See Note [Checking a definition alone].
checkAlone :: ReuseState -> TcM a -> TcM (a, Questions, SourceUses)
checkAlone state check = do
    env <- getGblEnv
    let source_ref = tcg_source_check env
        synth_ref  = tcg_synth_type_state env
    before       <- readTcRef source_ref
    synth_before <- readTcRef synth_ref
    writeTcRef source_ref (alone before)
    (outcome, questions) <- recordQuestions state (tryM check)
    after       <- readTcRef source_ref
    synth_after <- readTcRef synth_ref
    writeTcRef source_ref (merged before after)
    case outcome of
      Left _       -> failM
      Right result -> pure (result, questions, SourceUses
        { so_tables = scs_table_uses after, so_evaluated = scs_evaluated_uses after
        , so_bodies = scs_read_bodies after, so_type_heads = scs_type_heads after
        , so_rule_modules = Map.keys (scs_home_rule_deps after)
        , so_unclassified = unclassified_changed (alone before) after || not (same synth_before synth_after) })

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
