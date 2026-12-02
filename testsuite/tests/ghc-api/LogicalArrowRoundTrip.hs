module Main (main) where

import Control.Monad (forM_, unless)
import GHC.Builtin.WiredIn.Types (boolTy, intTy, manyDataConTy, matchableDataConTy, oneDataConTy, unmatchableDataConTy)
import GHC.Core.Coercion (Role(Nominal), coercionLKind, coercionRKind, mkNomReflCo, mkTyConAppCo)
import GHC.Core.Map.Type (emptyTypeMap, extendTypeMap, lookupTypeMap)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.Rep (mkFunTy)
import GHC.Core.Type (mkAppTy, mkAppTys, mkTyConApp, splitAppTy_maybe, splitAppTys, splitFunTy_maybe, splitTyConApp_maybe)
import GHC.Types.Var (FunTyFlag(..))

main :: IO ()
main =
  forM_ [unmatchableDataConTy, matchableDataConTy] $ \ma ->
    forM_ [manyDataConTy, oneDataConTy] $ \mult -> do
      let arrow flag = mkFunTy flag ma mult boolTy intTy
          p = arrow FTF_T_T
          l = arrow FTF_Logical
          table = extendTypeMap (extendTypeMap emptyTypeMap p False) l True
      unless (not (eqType l p) && lookupTypeMap table p == Just False
              && lookupTypeMap table l == Just True) $
        fail "argument obligation missing from equality or the type map"
      forM_ [FTF_T_T, FTF_Logical] $ \flag -> do
        let ty = arrow flag
            (headTy, args) = splitAppTys ty
            retainsMode rebuilt = eqType ty rebuilt && case splitFunTy_maybe rebuilt of
              Just (af, ma', mult', a, b) ->
                af == flag && eqType ma ma' && eqType mult mult' && eqType a boolTy && eqType b intTy
              Nothing -> False
        case (splitAppTy_maybe ty, splitTyConApp_maybe ty) of
          (Just (prefix, arg), Just (tc, tcArgs)) -> do
            let co = mkTyConAppCo Nominal tc (map mkNomReflCo tcArgs)
            unless (length tcArgs == 6 && all retainsMode
                    [mkAppTy prefix arg, mkAppTys headTy args, mkTyConApp tc tcArgs, coercionLKind co, coercionRKind co]) $
              fail "arrow application or coercion round trip changed its mode"
          _ -> fail "missing arrow application view"
