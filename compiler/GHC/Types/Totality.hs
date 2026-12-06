{-# LANGUAGE LambdaCase #-}
{-# LANGUAGE PatternSynonyms #-}

-- | The totality verdicts that a module records for its bindings, so that
-- importing modules can use them.
-- See Note [Totality verdicts in interfaces] in GHC.Tc.Gen.Totality.
module GHC.Types.Totality
  ( TotalityInfo (TotalityUnchecked, TotalityFun, TotalityDFun, TotalityDefault)
  , CallbackSubtermSummary (..)
  , totalityCallbackSummary
  , totalityFunWithCallbackSummary
  , TotalityProvenance (..)
  , mkPluginTotalityProv
  , mergeTotalityProv
  , isPluginTotalityProv
  , TotalityVerdict (..)
  , ReasonKind (..)
  ) where

import GHC.Prelude

import GHC.Types.Name (Name)
import GHC.Utils.Binary
import GHC.Utils.Outputable

import Control.DeepSeq (NFData (..))
import Data.List (sort)
import qualified Data.Semigroup as Semi

-- | The recorded totality of one binding.
data TotalityInfo
  = TotalityUnchecked
    -- ^ The module did not record a verdict
  | TotalityFunInfo !TotalityVerdict !(Maybe CallbackSubtermSummary)
  | TotalityDFun ![TotalityVerdict]
    -- ^ A dictionary function: one verdict for each field of the dictionary,
    -- the superclasses and then the methods
  | TotalityDefault !TotalityVerdict !(Maybe [Int])
    -- ^ A default method: its verdict, and the methods that it selects from
    -- its dictionary ('Nothing' when the dictionary escapes)
  deriving Eq

-- | The verdict of a function, a value or a record selector.
-- Construction records the verdict alone. Matching also accepts entries with
-- a callback summary.
pattern TotalityFun :: TotalityVerdict -> TotalityInfo
pattern TotalityFun verdict <- TotalityFunInfo verdict _ where
  TotalityFun verdict = TotalityFunInfo verdict Nothing

{-# COMPLETE TotalityUnchecked, TotalityFun, TotalityDFun, TotalityDefault :: TotalityInfo #-}

-- | The provider only calls the callback on proper subterms of the root
-- argument. The slots are zero-based Core argument positions that include
-- dictionaries and coercions and omit type arguments.
data CallbackSubtermSummary = CallbackSubtermSummary
  { callbackProviderArity :: !Int
  , callbackValueSlot     :: !Int
  , callbackRootSlot      :: !Int
  }
  deriving Eq

-- | Get the callback summary of a binding, if present.
totalityCallbackSummary :: TotalityInfo -> Maybe CallbackSubtermSummary
totalityCallbackSummary (TotalityFunInfo _ summary) = summary
totalityCallbackSummary _                           = Nothing

-- | Record a callback summary for a verdict established by the built-in
-- checker. Other verdicts and invalid slots leave only the verdict. The
-- caller must establish the subterm property separately.
totalityFunWithCallbackSummary :: TotalityVerdict -> CallbackSubtermSummary -> TotalityInfo
totalityFunWithCallbackSummary verdict summary
  | validCallbackSubtermSummary verdict summary = TotalityFunInfo verdict (Just summary)
  | otherwise                                   = TotalityFun verdict

validCallbackSubtermSummary :: TotalityVerdict -> CallbackSubtermSummary -> Bool
validCallbackSubtermSummary (VerdictTotal CoreTotalityProv) (CallbackSubtermSummary arity callback root) =
  arity > 0 && callback /= root && inBounds callback && inBounds root
  where
    inBounds slot = slot >= 0 && slot < arity
validCallbackSubtermSummary _ _ = False

-- | How a total verdict was established.
data TotalityProvenance
  = CoreTotalityProv
    -- ^ Verified by GHC's built-in totality checker.
  | PluginTotalityProv ![String]
    -- ^ Certified directly or transitively by one or more totality plugins.
    -- Non-empty, deduplicated, sorted lexicographically.
  deriving (Eq, Ord)

-- | Construct plugin provenance for one non-empty plugin identifier.
mkPluginTotalityProv :: String -> TotalityProvenance
mkPluginTotalityProv p = PluginTotalityProv [p]

-- | Merge two totality provenances. 'CoreTotalityProv' is the identity.
mergeTotalityProv :: TotalityProvenance -> TotalityProvenance -> TotalityProvenance
mergeTotalityProv CoreTotalityProv p = p
mergeTotalityProv p CoreTotalityProv = p
mergeTotalityProv a@(PluginTotalityProv [p]) (PluginTotalityProv [q])
  | p == q = a
mergeTotalityProv (PluginTotalityProv ps) (PluginTotalityProv qs) =
  PluginTotalityProv (dedupSorted (sort (ps ++ qs)))
  where
    dedupSorted [] = []
    dedupSorted [x] = [x]
    dedupSorted (x : y : xs)
      | x == y    = dedupSorted (y : xs)
      | otherwise = x : dedupSorted (y : xs)

-- | Return 'True' when a provenance records at least one totality plugin.
isPluginTotalityProv :: TotalityProvenance -> Bool
isPluginTotalityProv CoreTotalityProv       = False
isPluginTotalityProv (PluginTotalityProv _) = True

instance Semi.Semigroup TotalityProvenance where
  (<>) = mergeTotalityProv

instance Monoid TotalityProvenance where
  mempty = CoreTotalityProv

-- | Whether a binding is total, productive (guarded coinductive), total
-- assuming TERMINATING pragmas, definitely partial (not total), or
-- unverified (unknown).
data TotalityVerdict
  = VerdictTotal !TotalityProvenance
    -- ^ Proven total by GHC's built-in checker or a totality plugin.
  | VerdictProductive !TotalityProvenance
    -- ^ Proven productive (guarded corecursion on a coinductive datatype).
  | VerdictTotalAssuming ![Name]
    -- ^ Total assuming the listed TERMINATING functions terminate.
    -- Sorted by 'stableNameCmp'. Empty when all assumed names were
    -- unexported local bindings stripped from the interface.
  | VerdictNotTotal !ReasonKind !(Maybe Name)
    -- ^ Definitely partial or refuted (unconditional bottom, explicit
    -- PARTIAL pragma, or refuted by a totality-checking plugin).
  | VerdictUnknown !ReasonKind !(Maybe Name)
    -- ^ Could not verify totality (for example SCT no-decrease, branch-local
    -- bottom or missing cases, unchecked import, FFI, or plugin unknown).
  deriving Eq

-- | The kinds of reason why a binding is not verified as total.
data ReasonKind
  = ReasonMissingCases
  | ReasonPartialSelector
  | ReasonCallsBottom
  | ReasonDeferredTypeError
  | ReasonMissingRecordField
  | ReasonNonPositiveType
  | ReasonEscapingRecursion
  | ReasonNoDecrease
  | ReasonTooManyGraphs
  | ReasonRuleHead
  | ReasonCallsNotTotal
  | ReasonCallsUnchecked
  | ReasonInstance
  | ReasonForeignCall
  | ReasonUnsafe
  | ReasonLargeElim
  | ReasonUnsupported
  | ReasonSourceImport
  | ReasonPluginRefuted
  deriving (Eq, Enum, Bounded)

instance Outputable TotalityInfo where
  ppr TotalityUnchecked       = text "unchecked"
  ppr (TotalityFun v)         = ppr v
  ppr (TotalityDFun vs)       = text "dfun" <+> brackets (pprWithCommas ppr vs)
  ppr (TotalityDefault v sel) = text "default" <+> ppr v <+> maybe (text "escapes") ppr sel

instance Outputable CallbackSubtermSummary where
  ppr (CallbackSubtermSummary arity callback root) =
    braces (pprWithCommas (\(field, value) -> text field <+> equals <+> ppr value)
                         [("arity", arity), ("callback", callback), ("root", root)])

instance Outputable TotalityProvenance where
  ppr CoreTotalityProv        = text "core"
  ppr (PluginTotalityProv ps) = parens (text "plugin" <+> brackets (pprWithCommas text ps))

instance Outputable TotalityVerdict where
  ppr (VerdictTotal CoreTotalityProv)        = text "total"
  ppr (VerdictTotal (PluginTotalityProv ps)) =
    text "total" <+> parens (text "plugin" <+> brackets (pprWithCommas text ps))
  ppr (VerdictProductive CoreTotalityProv)        = text "productive"
  ppr (VerdictProductive (PluginTotalityProv ps)) =
    text "productive" <+> parens (text "plugin" <+> brackets (pprWithCommas text ps))
  ppr (VerdictTotalAssuming [])   = text "total assuming TERMINATING"
  ppr (VerdictTotalAssuming ns)   = text "total assuming TERMINATING" <+> parens (pprWithCommas ppr ns)
  ppr (VerdictNotTotal k culprit) = text "not total" <+> parens (ppr k <> maybe empty ((space <>) . ppr) culprit)
  ppr (VerdictUnknown k culprit)  = text "unknown" <+> parens (ppr k <> maybe empty ((space <>) . ppr) culprit)

instance Outputable ReasonKind where
  ppr k = text $ case k of
    ReasonMissingCases       -> "missing-cases"
    ReasonPartialSelector    -> "partial-selector"
    ReasonCallsBottom        -> "calls-bottom"
    ReasonDeferredTypeError  -> "deferred-type-error"
    ReasonMissingRecordField -> "missing-record-field"
    ReasonNonPositiveType    -> "non-positive-type"
    ReasonEscapingRecursion  -> "escaping-recursion"
    ReasonNoDecrease         -> "no-decrease"
    ReasonTooManyGraphs      -> "too-many-graphs"
    ReasonRuleHead           -> "rule-head"
    ReasonCallsNotTotal      -> "calls-not-total"
    ReasonCallsUnchecked     -> "calls-unchecked"
    ReasonInstance           -> "instance"
    ReasonForeignCall        -> "foreign-call"
    ReasonUnsafe             -> "unsafe"
    ReasonLargeElim          -> "large-elimination"
    ReasonUnsupported        -> "unsupported"
    ReasonSourceImport       -> "source-import"
    ReasonPluginRefuted      -> "plugin-refuted"

instance NFData TotalityInfo where
  rnf TotalityUnchecked       = ()
  rnf (TotalityFunInfo v summary) = rnf v `seq` rnf summary
  rnf (TotalityDFun vs)       = rnf vs
  rnf (TotalityDefault v sel) = rnf v `seq` rnf sel

instance NFData CallbackSubtermSummary where
  rnf summary = summary `seq` ()

instance NFData TotalityProvenance where
  rnf CoreTotalityProv        = ()
  rnf (PluginTotalityProv ps) = rnf ps

instance NFData TotalityVerdict where
  rnf (VerdictTotal p)            = rnf p
  rnf (VerdictProductive p)       = rnf p
  rnf (VerdictTotalAssuming ns)   = rnf ns
  rnf (VerdictNotTotal k culprit) = k `seq` rnf culprit
  rnf (VerdictUnknown k culprit)  = k `seq` rnf culprit

instance Binary TotalityInfo where
  -- Keep the original tags for entries without callback summaries.
  put_ bh TotalityUnchecked       = putByte bh 0
  put_ bh (TotalityFunInfo v Nothing) = putByte bh 1 >> put_ bh v
  put_ bh (TotalityDFun vs)       = putByte bh 2 >> put_ bh vs
  put_ bh (TotalityDefault v sel) = putByte bh 3 >> put_ bh v >> put_ bh sel
  put_ bh (TotalityFunInfo v (Just (CallbackSubtermSummary arity callback root))) = do
    putByte bh 4
    put_ bh v
    put_ bh arity
    put_ bh callback
    put_ bh root
  get bh = getByte bh >>= \case
    0 -> pure TotalityUnchecked
    1 -> TotalityFun <$> get bh
    2 -> TotalityDFun <$> get bh
    3 -> TotalityDefault <$> get bh <*> get bh
    4 -> do
      verdict <- get bh
      summary <- CallbackSubtermSummary <$> get bh <*> get bh <*> get bh
      if validCallbackSubtermSummary verdict summary
        then pure (TotalityFunInfo verdict (Just summary))
        else fail "Invalid totality callback subterm summary"
    _ -> fail "Invalid totality information tag"

instance Binary TotalityProvenance where
  put_ bh CoreTotalityProv        = putByte bh 0
  put_ bh (PluginTotalityProv ps) = putByte bh 1 >> put_ bh ps
  get bh = getByte bh >>= \case
    0 -> pure CoreTotalityProv
    1 -> PluginTotalityProv <$> get bh
    _ -> fail "Invalid totality provenance tag"

instance Binary TotalityVerdict where
  put_ bh (VerdictTotal CoreTotalityProv)        = putByte bh 0
  put_ bh (VerdictNotTotal k culprit)            = putByte bh 1 >> put_ bh k >> put_ bh culprit
  put_ bh (VerdictTotalAssuming ns)              = putByte bh 2 >> put_ bh ns
  put_ bh (VerdictTotal (PluginTotalityProv ps)) = putByte bh 3 >> put_ bh ps
  put_ bh (VerdictUnknown k culprit)             = putByte bh 4 >> put_ bh k >> put_ bh culprit
  put_ bh (VerdictProductive prov)               = putByte bh 5 >> put_ bh prov
  get bh = getByte bh >>= \case
    0 -> pure (VerdictTotal CoreTotalityProv)
    1 -> VerdictNotTotal <$> get bh <*> get bh
    2 -> VerdictTotalAssuming <$> get bh
    3 -> VerdictTotal . PluginTotalityProv <$> get bh
    4 -> VerdictUnknown <$> get bh <*> get bh
    5 -> VerdictProductive <$> get bh
    _ -> fail "Invalid totality verdict tag"

instance Binary ReasonKind where
  put_ bh k = putByte bh (fromIntegral (fromEnum k))
  get bh = toEnum . fromIntegral <$> getByte bh
