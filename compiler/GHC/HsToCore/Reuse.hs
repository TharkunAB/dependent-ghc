-- | The Core of a definition in the form that -freuse-definitions stores.
module GHC.HsToCore.Reuse
  ( storedForm
  ) where

import GHC.Prelude

import GHC.Core (CoreExpr)
import GHC.Core.FVs (exprFreeVarsList)
import GHC.Core.Tidy (tidyExpr)
import GHC.CoreToIface (toIfaceExpr)
import GHC.Driver.Env (hsc_logger)
import GHC.HsToCore.Monad
import GHC.HsToCore.Types (ds_if_env, ds_mod, ds_reuse, ds_type_env)
import GHC.Iface.Recomp.Binary (computeFingerprint, putNameLiterally)
import GHC.IfaceToCore (tcIfaceExpr)
import GHC.Tc.Reuse.State
import GHC.Tc.Types (IfGblEnv(if_rec_types))
import GHC.Tc.Utils.Monad (getGblEnv, setEnvs, tryM, updTopEnv)
import GHC.Types.Id (idName, isId)
import GHC.Types.Name (Name, getName, isExternalName)
import GHC.Types.TypeEnv (extendTypeEnvWithIds, lookupTypeEnv)
import GHC.Types.Var.Env (emptyTidyEnv)
import GHC.Driver.Env.KnotVars (KnotVars(..))
import GHC.Utils.Logger (pushLogHook)

import Control.Monad.IO.Class (liftIO)
import Data.List (partition)
import Data.Maybe (isNothing)

{- Note [Core in the form that GHC stores]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
-freuse-definitions stores the Core of a function as interface syntax. If GHC writes
Core and reads it again, it gets equivalent Core, but not the same Core:

* The tidier makes the names of local variables distinct: x, x1 and so on. These
  names can enter the interface with an unfolding.
* The reader computes the type of a case binder and of a case again, and it looks up
  the global names in the current environment.

So a module with a reused function could get another interface than a new build. To
prevent this, the desugarer gives the stored form also to a function that GHC has just
checked: 'storedForm' writes and reads the Core of each function that GHC can
reuse. Then both builds work with the same Core.

The readers of Core ask at different times: for an early table, for the final tables,
and for the program. The reader of the interface syntax takes a global name from the
environment at that time, so a call has the table that the function has then. The
program also sees the evidence of the module ('nospec'). If the forms of one function
differ, then GHC must store more than one ('rs_core_forms' counts them).

GHC does not store a function whose Core mentions evidence at the top level, or whose
Core it cannot read again. Such a function keeps its Core.
-}

-- | The Core of a function after GHC wrote and read it. 'Nothing' without
-- -freuse-definitions, or if GHC cannot store it.
-- See Note [Core in the form that GHC stores].
storedForm :: Name -> CoreExpr -> DsM (Maybe CoreExpr)
storedForm name rhs = do
    env <- getGblEnv
    case ds_reuse env of
      Nothing -> pure Nothing
      Just st -> do
        wanted <- liftIO (isReusableSource st name)
        if not wanted then pure Nothing else do
          let (if_gbl, if_lcl) = ds_if_env env
              (siblings, others) = partition (isExternalName . getName) (exprFreeVarsList rhs)
              type_env = ds_type_env env
              -- In an early round, the environment does not have all functions yet.
              type_env' = extendTypeEnvWithIds type_env
                [ v | v <- siblings, isId v, isNothing (lookupTypeEnv type_env (idName v)) ]
              this_mod = ds_mod env
              if_gbl' = if_gbl { if_rec_types = KnotVars [this_mod] $ \mod ->
                                   if mod == this_mod then Just (pure type_env') else Nothing }
              expr  = toIfaceExpr (tidyExpr emptyTidyEnv rhs)
              quiet = updTopEnv (\hsc -> hsc { hsc_logger = pushLogHook (\_ _ _ _ _ -> pure ()) (hsc_logger hsc) })
              no why = liftIO (addCoreForm st name (Left why)) >> pure Nothing
          if not (null others) then no "its Core mentions evidence at the top level" else do
            result <- quiet (tryM (setEnvs (if_gbl', if_lcl) (tcIfaceExpr expr)))
            case result of
              Left _     -> no "GHC cannot read its Core again"
              Right core -> do
                liftIO (addCoreForm st name (Right (computeFingerprint putNameLiterally expr)))
                pure (Just core)
