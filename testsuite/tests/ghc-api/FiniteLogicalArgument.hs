module Main (main) where

import Control.Monad (unless)
import GHC (CoreModule(..), compileToCoreModule, getSessionDynFlags, runGhc, setSessionDynFlags)
import GHC.Core (Expr(..), flattenBinds)
import GHC.Core.DataCon (dataConWorkId)
import GHC.Core.Termination (isFiniteLogicalArgument)
import GHC.Core.TyCon (tyConDataCons)
import GHC.Types.Name (getOccString)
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
      unless (all isFiniteLogicalArgument [z, two, goodPair]) $
        fail "closed constructor tree"
      unless (all (not . isFiniteLogicalArgument) [s, App pair z, cyclic, openPair]) $
        fail "incomplete constructor tree"
    _ -> fail "missing source constructors or binding"
