-- | Minimal exploratory stub illustrating a GHC plugin using 'typeEvalPlugin'
-- to reduce stuck open type-level applications (such as XTT path endpoint
-- evaluation @at p i0 ~> x@ or OTT @castObs@).
-- See docs/dependent-haskell/specs/ott-xtt-spike.md.
module TypeEvalPluginSpike (plugin) where

import GHC.Plugins
  ( Plugin(..), TypeEvalPlugin(..), defaultPlugin, purePlugin )

-- | Example plugin registering a 'typeEvalPlugin' hook alongside 'purePlugin'.
-- A real OTT or XTT plugin matches its library heads (such as @at@, @coe@,
-- @ObsEq@, or @castObs@) on the instantiated 'CoreExpr' and returns
-- @Just reduced_ty@ when endpoints or structural rules fire, paired with a
-- 'tcPlugin' (emitting @UnivCo (PluginProv ...)@) and an 'installCoreToDos'
-- verifier (checking @TotalityFun VerdictTotal@ and @seq@/case freedom on @I@).
plugin :: Plugin
plugin = defaultPlugin
  { typeEvalPlugin = \_opts -> Just TypeEvalPlugin
      { typeEvalStep = \_head _result_kind _operands -> pure Nothing
      }
  , pluginRecompile = purePlugin
  }
