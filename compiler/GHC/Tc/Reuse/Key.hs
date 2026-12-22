-- | What must be the same for all stored results of a module.
module GHC.Tc.Reuse.Key
  ( hashFlags
  ) where

import GHC.Prelude

import qualified GHC.Data.EnumSet as EnumSet
import GHC.Driver.Backend (backendName)
import GHC.Driver.DynFlags
import GHC.Types.Basic (IntWithInf)
import GHC.Utils.Fingerprint (Fingerprint, fingerprintString)
import GHC.Utils.Outputable (ppr, showSDocUnsafe)

-- | Hash the flags that can change the result of a check.
--
-- The recompilation check compares fewer flags: it leaves out the warnings, and GHCi
-- ignores the optimisation flags. But GHC stores only the result of a check without a
-- message, and after a change of the flags the check can give one. So this covers all
-- extensions, general flags and warnings, and the limits of the solver and of the
-- coverage checker. A general flag that does not matter only costs a reuse.
hashFlags :: DynFlags -> Fingerprint
hashFlags dflags = fingerprintString $ show
    ( ( enums (extensionFlags dflags), enums (foldr EnumSet.delete (generalFlags dflags) harmless)
      , enums (warningFlags dflags), enums (fatalWarningFlags dflags)
      , show (customWarningCategories dflags), show (fatalCustomWarningCategories dflags)
      , fmap fromEnum (language dflags) )
    , ( show (backendName (backend dflags)), mode_number (ghcMode dflags), show (ways dflags)
      , showSDocUnsafe (ppr (safeHaskell dflags)), safeInfer dflags, debugLevel dflags )
    , ( maxPmCheckModels dflags, maxUncoveredPatterns dflags, limit (reductionDepth dflags), limit (solverIterations dflags)
      , givensFuel dflags, wantedsFuel dflags, qcsFuel dflags )
    )
  where
    -- They do not change a result: one only compares, the other one says where to print.
    harmless = [Opt_CheckReusedDefinitions, Opt_DumpToFile]
    enums :: Enum a => EnumSet.EnumSet a -> [Int]
    enums = map fromEnum . EnumSet.toList
    limit :: IntWithInf -> String
    limit = showSDocUnsafe . ppr
    mode_number mode = case mode of { CompManager -> 0 :: Int; OneShot -> 1; MkDepend -> 2 }
