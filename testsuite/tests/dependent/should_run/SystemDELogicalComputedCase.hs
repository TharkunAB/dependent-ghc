{-# LANGUAGE CPP, DependentTypes #-}
module Main (main) where

import GHC.TerminationMode (L)
import SystemDELogicalStructuralCase (accept)

constructorCase :: Bool
constructorCase = accept (case Just True of Nothing -> False; Just b -> b)

conditionalCase :: Bool %L -> Bool
conditionalCase flag = accept (case if flag then Nothing else Just True of
  Nothing -> False
  _ -> True)

fieldCase :: Bool %L -> Bool
fieldCase flag = accept (case if flag then Just flag else Just True of
  Just field -> field
  _ -> False)

wildcardCase :: Bool
wildcardCase = accept (case Just True of _ -> False)

#ifdef CASE_PROGRAMMATIC
bad :: Bool -> Bool
bad flag = accept (case Just flag of _ -> True)
#endif
#ifdef CASE_BOTTOM
bad :: Bool
bad = accept (case Just (if True then True else undefined) of _ -> True)
#endif
#ifdef CASE_MISSING
bad :: Bool
bad = accept (case Just True of Nothing -> False)
#endif
#ifdef CASE_DUPLICATE
bad :: Bool
bad = accept (case Just True of Just b -> b; Just _ -> True; _ -> False)
#endif
#ifdef CASE_EARLY_DEFAULT
bad :: Bool
bad = accept (case Just True of _ -> True; Nothing -> False)
#endif
#ifdef CASE_FALLBACK
bad :: Bool
bad = accept (case Just True of Just b -> b; _ -> undefined)
#endif
#ifdef CASE_GUARD
bad :: Bool
bad = accept (case Just True of Just b | True -> b; _ -> False)
#endif

main :: IO ()
main = print (constructorCase, conditionalCase True, conditionalCase False,
              fieldCase False, wildcardCase,
              case (undefined :: Maybe Bool) of _ -> True)
