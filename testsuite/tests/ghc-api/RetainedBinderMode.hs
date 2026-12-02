module Main (main) where

import Control.Monad (forM_, unless)
import GHC.Builtin.WiredIn.Types (boolTy, manyDataConTy)
import GHC.Core.Map.Type (emptyTypeMap, extendTypeMap, lookupTypeMap)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (Type (..), mkDepFunTyWithVis)
import GHC.Data.FastString (fsLit)
import GHC.Types.Id (mkSysLocal)
import GHC.Types.Unique (mkUniqueGrimilyWithTag)
import GHC.Types.Var
import GHC.Utils.Binary

check :: String -> Bool -> IO ()
check label ok = unless ok (fail label)

main :: IO ()
main = do
  let flags = [setDepFunTermMode mode vis
              | mode <- [ProgrammaticMode, LogicalMode]
              , vis <- [DepFunVisible, DepFunInvisible, DepFunInferred]]
      binder = mkSysLocal (fsLit "n") (mkUniqueGrimilyWithTag 'n' 42) manyDataConTy boolTy
      ty vis = mkDepFunTyWithVis vis binder boolTy
      types = map ty flags
  forM_ (zip [0..] flags) $ \(tag, flag) -> do
    writer <- openBinMem 16
    begin <- tellBinWriter writer
    put_ writer flag
    end <- tellBinWriter writer
    reader <- freezeWriteHandle writer
    seekBinReader reader begin
    raw <- getByte reader
    check "interface tag" (raw == tag)
    seekBinReader reader begin
    decoded <- get reader
    consumed <- tellBinReader reader
    check "interface decode" (decoded == flag && consumed == end)
    check "type-map normalization" (depFunTermMode (normalizeDepFunVis flag) == depFunTermMode flag)
    forM_ flags $ \other -> do
      let same = depFunTermMode flag == depFunTermMode other
              && isInvisibleDepFunFlag flag == isInvisibleDepFunFlag other
      check "retained equality" (eqDepFunVis flag other == same)
      check "retained ordering" ((cmpDepFunVis flag other == EQ) == same)
      check "type equality" (eqType (ty flag) (ty other) == same)
      let table = extendTypeMap emptyTypeMap (ty flag) True
      check "type-map lookup" (lookupTypeMap table (ty other) == if same then Just True else Nothing)
  case types of
    [FunTy {}, DepFunTy {}, DepFunTy {}, DepFunTy {}, DepFunTy {}, DepFunTy {}] -> pure ()
    _ -> fail "vacuous binder canonicalization"
