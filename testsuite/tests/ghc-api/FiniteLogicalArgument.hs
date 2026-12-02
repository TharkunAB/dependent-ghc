module Main (main) where

import Control.Monad (unless)
import GHC (CoreModule(..), compileToCoreModule, getSessionDynFlags, runGhc, setSessionDynFlags)
import GHC.Builtin.WiredIn.Types (manyDataConTy)
import GHC.Core (Expr(..), flattenBinds)
import GHC.Core.DataCon (dataConWorkId)
import GHC.Core.Termination (isFiniteLogicalArgument)
import GHC.Core.TyCon (tyConDataCons)
import GHC.Core.Utils (exprType)
import GHC.Data.FastString (fsLit)
import GHC.Types.Id (mkSysLocal)
import GHC.Types.Name (getOccString)
import GHC.Types.Unique (mkUniqueGrimilyWithTag)
import GHC.Types.TypeEnv (typeEnvTyCons)
import System.Environment (getArgs)

main :: IO ()
main = do
  [libdir] <- getArgs
  core <- runGhc (Just libdir) $ do
    getSessionDynFlags >>= setSessionDynFlags
    compileToCoreModule "FiniteLogicalArgumentData.hs"
  let workers = [(getOccString con, Var (dataConWorkId con))
                | tc <- typeEnvTyCons (cm_types core), con <- tyConDataCons tc]
      bindings = [(getOccString v, Var v) | (v, _) <- flattenBinds (cm_binds core)]
  case (lookup "Z" workers, lookup "S" workers, lookup "Pair" workers, lookup "cycleNat" bindings) of
    (Just z, Just s, Just pair, Just cyclic) -> do
      let two = App s (App s z)
          goodPair = App (App pair two) z
          openPair = App (App pair z) (App s cyclic)
          local n = mkSysLocal (fsLit "index") (mkUniqueGrimilyWithTag 'i' n) manyDataConTy (exprType z)
          inScope v = v == local 1
      unless (isFiniteLogicalArgument inScope (App s (Var (local 1)))
              && not (isFiniteLogicalArgument inScope (App s (Var (local 2))))) $
        fail "logical variable must be in lexical scope"
      unless (all (isFiniteLogicalArgument (const False)) [z, two, goodPair]) $
        fail "closed constructor tree"
      unless (all (not . isFiniteLogicalArgument (const False)) [s, App pair z, cyclic, openPair]) $
        fail "incomplete constructor tree"
    _ -> fail "missing source constructors or binding"
