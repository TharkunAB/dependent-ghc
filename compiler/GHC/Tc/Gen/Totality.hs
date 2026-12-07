{-# LANGUAGE PatternSynonyms #-}
-- | Totality and strict positivity checks for top-level bindings and
-- algebraic datatypes.
-- See Note [Advisory totality report].
module GHC.Tc.Gen.Totality
  ( TotalityStatus (..)
  , TotalityReason (..)
  , SharedDesugar (..)
  , enableSharedPmcFlags
  , filterUserDsMessages
  , checkModuleTotality
  , setTotalityVerdicts
  , copyTotalityVerdicts
  ) where

import GHC.Prelude

import GHC.Builtin.KnownKeys
  ( patErrorIdKey, recConErrorIdKey, recSelErrorIdKey, typeErrorIdKey, unpackCStringAppendIdKey
  , unpackCStringAppendUtf8IdKey, unpackCStringFoldrIdKey, unpackCStringFoldrUtf8IdKey
  , unpackCStringIdKey, unpackCStringUtf8IdKey, cstringLengthIdKey
  , unsafeCoercePrimIdKey, unsafeEqualityProofIdKey, unsatisfiableIdKey, withDictClassKey
  , cONSTRAINTTyConKey, tYPETyConKey )
import GHC.Builtin.Modules (gHC_INTERNAL_ERR, gHC_TYPES)
import GHC.Builtin.PrimOps (PrimOp (..), isComparisonPrimOp)
import GHC.Builtin.WiredIn.Types
  ( boolTyCon, consDataConName, listTyConName, nilDataConName, tupleDataCon, tupleTyCon )
import GHC.Core
  ( Alt (..), AltCon (..), Bind (..), CoreArg, CoreExpr, CoreProgram, CoreRule (..), Expr (..)
  , bindersOfBinds, collectArgs, flattenBinds, isNativeIndexDataAlt, isValArg
  , maybeUnfoldingTemplate, mkApps, mkLams, notOrphan, splitNativeIndexedDataAlt )
import GHC.Core.Class (Class, classAllSelIds, classKey, classSCTheta, classTyCon)
import GHC.Core.Coercion (coercionKind)
import GHC.Core.Coercion.Axiom (ClosedTyFam (..), CoAxBranch, coAxBranchRHS, coAxiomBranches, fromBranches)
import GHC.Core.ConLike (ConLike (..))
import GHC.Core.DataCon
  ( DataCon, dataConExTyCoVars, dataConFullSig, dataConHasLateEvidence, dataConName
  , dataConRepArgBinders, dataConRepArgTys, dataConRepArity, dataConTyCon, eqSpecPair
  , dataConEqSpecPreds )
import GHC.Core.FamInstEnv (FamInstEnvs, normaliseTypeWithFuel)
import GHC.Core.FVs (exprFreeIds, exprFreeVars, exprSomeFreeVarsList, exprsFreeVars)
import GHC.Core.Make (mkWildValBinder)
import GHC.Core.Multiplicity (pattern ManyTy, scaledThing)
import GHC.Core.Predicate (Pred (..), classifyPredType, getClassPredTys_maybe, isDictTy, isEqualityClass)
import GHC.Core.Reduction (reductionReducedType)
import GHC.Core.Rules (RuleBase, RuleEnv (..), emptyRuleEnv, getRules)
import GHC.Core.Rules.Trust (bootRuleUnit, ruleReach, trustedClosedRule)
import GHC.Core.SimpleOpt (SimpleOpts(so_eta_red), simpleOptExpr)
import GHC.Core.Subst (extendSubstList, mkEmptySubst, substCo, substExprSC)
import GHC.Core.Utils (exprType)
import GHC.Core.Dependent (hasExistentialExpr, hasNativeDependentExpr)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.FVs (tyCoVarsOfType, tyCoVarsOfTypes, tyConsOfType, tyConsOfTypes)
import GHC.Core.TyCo.Rep (Coercion (GRefl, Refl), Kind, MCoercion (MRefl), Type (..))
import GHC.Core.TyCo.Subst (extendSubstInScopeSetFromSource)
import GHC.Core.TyCon
  ( TyCon
  , closedFamilyTyConCoAxiom_maybe
  , closedTypeFamily_maybe
  , isAbstractTyCon
  , isAlgTyCon
  , isAssumedTrustedTyCon
  , isClassTyCon
  , isFamilyTyCon
  , isNewTyCon
  , isOpenFamilyTyCon
  , isPromotedDataCon
  , isTypeSynonymTyCon
  , synTyConRhs_maybe
  , tyConArity
  , tyConDataCons
  , tyConName
  , tyConResKind
  , tyConSingleDataCon_maybe
  , tyConTyVars
  )
import GHC.Core.Type
  ( coreFullView
  , expandTypeSynonyms
  , getTyVar_maybe
  , isCoercionTy
  , mkTvSubstPrs
  , mkTyVarTy
  , mkTyVarTys
  , splitAppTys
  , substTy
  , substTyWithUnchecked
  , substVarBndrs
  , tcIsLiftedTypeKind
  , tyConAppTyCon_maybe
  )
import GHC.Data.Pair (Pair (..))
import GHC.Data.Bag (bagToList, filterBag)
import GHC.Data.FastString (fsLit)
import GHC.Data.Graph.Directed
  ( Node (..)
  , SCC (..)
  , flattenSCC
  , stronglyConnCompFromEdgedVerticesUniq
  )
import GHC.Data.Maybe (MaybeErr (..))
import GHC.Data.OrdList (fromOL)
import GHC.Driver.Config (initSimpleOpts)
import GHC.Driver.Config.Diagnostic (initDiagOpts)
import GHC.Driver.DynFlags
  ( DumpFlag (Opt_D_dump_totality)
  , DynFlags
  , GeneralFlag (Opt_EnableRewriteRules, Opt_Hpc, Opt_WriteTotality)
  , WarningFlag (..)
  , ghcMode
  , gopt
  , gopt_unset
  , initPromotionTickContext
  , isOneShot
  , targetPlatform
  , wopt
  , wopt_set
  , wopt_unset
  )
import GHC.Driver.Env
  ( HscEnv (..), hscEPS, hscUpdateFlags, hsc_HUG, hsc_all_home_unit_ids
  , hsc_home_unit, hsc_unit_env, hsc_units, hugRulesBelow, lookupType )
import GHC.Driver.Plugins (mapPlugins, totalityCheckPlugin)
import GHC.Hs
import GHC.HsToCore.Binds (dsEvBinds, dsTopLHsBinds)
import GHC.HsToCore.Errors.Types (DsMessage (..), ExhaustivityCheckType (..), TrustedSubject (..))
import GHC.HsToCore.Monad (initDs)
import GHC.HsToCore.Pmc.Ppr (pprUncovered)
import GHC.HsToCore.Pmc.Utils (exhaustive)
import GHC.HsToCore.Types (DsGblEnv (..))
import GHC.Iface.Env (lookupNameCache)
import GHC.Iface.Load (findAndReadIface, importDecl)
import GHC.Iface.Syntax (IfaceDecl (IfaceId, ifIdTotality, ifName))
import GHC.Platform (platformWordSizeInBits)
import GHC.Tc.Gen.CallbackSubterms (callbackSubtermSummary)
import GHC.Tc.Gen.SourceTable (sourceRuleOwners)
import GHC.Tc.Gen.SizeChange
  ( SctVerdict (..), SizeArg (..), SizePat (..), callGraph, extendedNoContextSct, extendedSct, maxSctGraphs, sizeChange )
import GHC.Tc.Types
  ( TcGblEnv (..)
  , TotalityCheckCtx (..)
  , TotalityCheckPlugin (..)
  , TotalityPluginResult (..)
  , tcVisibleOrphanMods
  )
import qualified GHC.Tc.Types as TcTypes (TotalityBinding (..))
import GHC.Tc.Types.Evidence (HsWrapper, TcEvBinds)
import GHC.Tc.Utils.Monad (initIfaceLoad, updGblEnv)
import GHC.Types.Basic (DoPmc (..), Origin (..), SourceTableOrigin (NominalSourceTable), requiresPMC)
import GHC.Types.CompleteMatch (CompleteMatchX (..), CompleteMatches)
import GHC.Types.Error
  ( Messages
  , MsgEnvelope (..)
  , addMessage
  , emptyMessages
  , getMessages
  , isIntrinsicErrorMessage
  , mkMessages
  )
import GHC.Types.Id
  ( Id, globaliseId, idCoreRules, idDetails, idInfo, idMult, idName, idType, modifyIdInfo
  , isClassOpId_maybe, isDFunId, isDataConId_maybe, isDataConWorkId_maybe
  , isDataConWrapId_maybe, isDeadEndId, isFCallId, isJoinId, isPrimOpId_maybe
  , isWithheldBodyId, realIdUnfolding )
import GHC.Types.InlinePragma (isNeverActive)
import GHC.Types.Literal (LitNumType (..), Literal (LitNumber, LitString))
import GHC.Types.Name
  ( Name
  , getOccName
  , isDefaultMethodOcc
  , isDerivedOccName
  , isExternalName
  , isTcOcc
  , isWiredInName
  , nameModule_maybe
  , nameSrcSpan
  , nameUnique
  , occNameFS
  , occNameString
  , sourceTableTermOcc
  , stableNameCmp
  , uninterpretedTermOcc
  , wiredInNameTyThing_maybe
  )
import GHC.Types.Name.Cache (NameCache (..), lookupOrigNameCache)
import GHC.Types.Name.Env (NameEnv, elemNameEnv, emptyNameEnv, extendNameEnv, extendNameEnvList, isEmptyNameEnv, lookupNameEnv, mkNameEnv, nonDetNameEnvElts)
import GHC.Types.Name.Ppr (mkNamePprCtx)
import GHC.Types.Name.Set (NameSet, elemNameSet, emptyNameSet, extendNameSet, extendNameSetList, isEmptyNameSet, mkNameSet, unionNameSet, unitNameSet)
import GHC.Types.SourceFile (isHsBootOrSig)
import GHC.Types.SrcLoc
  ( GenLocated (..)
  , SrcSpan (..)
  , isGeneratedSrcSpan
  , leftmost_smallest
  , srcSpanStartCol
  , srcSpanStartLine
  , unLoc
  )
import GHC.Types.Totality
  ( CallbackSubtermSummary (..)
  , DFunFieldTotality (..)
  , DictParamFootprint
  , DictUsage (..)
  , ReasonKind (..)
  , TotalityAssumptions (..)
  , TotalityInfo (..)
  , TotalityProvenance (..)
  , TotalityVerdict (..)
  , dfunFieldWholeVerdict
  , emptyTotalityAssumptions
  , fillStrippedAssumptions
  , filterTotalityAssumptions
  , isEmptyTotalityAssumptions
  , lookupDictUsage
  , maxDictUsageDepth
  , mergeDictUsage
  , mergeTotalityAssumptions
  , mergeTotalityProv
  , mkPluginTotalityProv
  , nestPathUsage
  , pprTotalityAssumptions
  , terminatingAssumptions
  , totalityCallbackSummary
  , totalityDictFootprint
  , totalityFunWithSummaries
  , totalityInfoHasPendingBoot
  , trustedAssumptions
  )
import GHC.Types.TyThing (TyThing (..))
import GHC.Types.TypeEnv (TypeEnv, extendTypeEnv, lookupTypeEnv)
import GHC.Types.Unique (hasKey)
import GHC.Types.Unique.DSet (uniqDSetToList)
import GHC.Types.Unique.FM (lookupUFM, nonDetEltsUFM)
import GHC.Types.Unique.Set (UniqSet, addOneToUniqSet, emptyUniqSet, minusUniqSet, mkUniqSet, nonDetEltsUniqSet, unionManyUniqSets, unionUniqSets)
import GHC.Types.Var (TyVar, Var, binderType, binderVar, isCoVar, isId, isInvisibleFunArg, isNonCoVarId, isTyVar, tyVarKind, varType)
import GHC.Types.Var.Env (VarEnv, delVarEnv, delVarEnvList, emptyVarEnv, extendVarEnv, extendVarEnvList, lookupVarEnv, mkInScopeSet, mkVarEnv)
import GHC.Types.Var.Set
  ( VarSet
  , delVarSet
  , delVarSetList
  , elemVarSet
  , emptyVarSet
  , extendVarSet
  , extendVarSetList
  , intersectVarSet
  , isEmptyVarSet
  , minusVarSet
  , mkVarSet
  , sizeVarSet
  , unionVarSet
  , unitVarSet
  )
import GHC.Unit.External (ExternalPackageState (..))
import GHC.Unit.Home (homeUnitId)
import qualified GHC.Unit.Home.Graph as HUG
import GHC.Unit.Home.ModInfo (hm_details, hm_iface)
import GHC.Unit.Module (Module, getModuleInstantiation, isHoleModule, isInteractiveModule, mkModule, moduleName, moduleUnit, moduleUnitId, toUnitId)
import GHC.Unit.Module.Deps (ImportAvails (..))
import GHC.Unit.Module.Env (ModuleEnv, ModuleSet, elemModuleSet, emptyModuleEnv, extendModuleEnv, lookupInstalledModuleEnv, lookupModuleEnv)
import GHC.Unit.Module.ModDetails (md_types)
import GHC.Unit.Module.ModIface (ModIface, mi_decls, mi_hsc_src)
import GHC.Unit.State (UnitState)
import GHC.Unit.Types (GenWithIsBoot (..))
import GHC.Utils.Error (mkMsgEnvelope)
import GHC.Utils.Logger (DumpFormat (FormatText), logHasDumpFlag, putDumpFileMaybe')
import GHC.Types.Id.Info (IdDetails (..), setTotalityInfo, totalityInfo)
import GHC.Utils.Misc (equalLength)
import GHC.Utils.Panic (GhcException (Signal))
import GHC.Utils.Outputable

import Control.Concurrent.MVar (readMVar)
import Control.DeepSeq (rnf)
import Control.Exception (bracket, catch, evaluate, throwIO)
import Control.Monad (foldM, mfilter, unless, when)
import qualified Data.ByteString.Char8 as BS8
import Data.Char (isSpace)
import Data.Data (Data, cast, gmapQ, gmapT)
import Data.Foldable (toList)
import qualified Data.IntMap.Strict as IntMap
import Data.IORef (IORef, modifyIORef', newIORef, readIORef, writeIORef)
import Data.List (isPrefixOf, sortBy)
import qualified Data.List as List
import Data.Maybe (catMaybes, fromMaybe, isJust, isNothing, listToMaybe, mapMaybe, maybeToList)
import Data.Ord (comparing)
import qualified Data.Semigroup as Semi
import qualified Data.Set as Set

{- Note [Advisory totality report]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
GHC Proposal #378 (Section 4.10) keeps Haskell partial by default. Type
conversion, proof erasure, and module interfaces do not assume termination.
At the same time, authors of proofs and indexed programs want local feedback
on strict positivity and whether a function is total; see GHC Proposal #378
(§4.13) and Casinghino, Sjöberg and Weirich (POPL 2014).

These opt-in controls drive checkModuleTotality (none enabled by -Wall or
-XDependentTypes):
  1. -ddump-totality dumps one line per user binding (plus any non-positive
     local datatypes) through GHC's standard dump logger. It never fails
     compilation, even under -Werror.
  2. -Wnon-positive-datatypes emits DsNonPositiveDatatype warnings on user
     data and newtype declarations that contain a non-strictly-positive
     recursive occurrence (including mutual recursion, type families and
     expanded synonyms).
  3. -Wnon-total-bindings emits DsNonTotalBinding warnings on user top-level
     bindings that are classified as unknown (not verified as total, not
     total assuming TERMINATING, and not annotated with a PARTIAL pragma).
  4. -Wterminating-pragmas is a standalone opt-in audit flag that emits
     DsAssumedTermination warnings on user top-level bindings that carry a
     TERMINATING pragma or rely transitively on one.
  5. The warning group -Wnon-total (formerly -Wtotality, now deprecated)
     enables -Wnon-positive-datatypes and -Wnon-total-bindings, so
     -Werror=non-total rejects non-positive datatypes and unannotated
     non-total bindings while respecting explicit PARTIAL and TERMINATING
     pragmas.
  6. Per-binding {-# TOTAL f #-} and {-# PARTIAL f #-} pragmas; see
     Note [The TOTAL and PARTIAL pragmas].

None of these flags alter Core conversion, simplifier rules, or .hi files.
-fwrite-totality records the verdicts in the interface; see
Note [Totality verdicts in interfaces].

A binding is total when, for all finite total arguments, its evaluation to
weak head normal form terminates without an exception and gives a total
value. A function argument is total when it maps total inputs to total
outputs (Danielsson, Hughes, Jansson and Gibbons, "Fast and Loose Reasoning
is Morally Correct", POPL 2006). So `apply f x = f x` is total relative to
`f`. The check does not check productivity: `ones = 1 : ones` is not total.

A binding is `total` when it is covered, its desugared Core meets the
obligations of Note [Totality of desugared Core], and its recursion passes
the size-change test. A binding that has no other failure but relies on one
or more TERMINATING pragmas (directly or transitively) is
`total assuming TERMINATING`, listing the assumed functions deterministically.
Otherwise it is `unknown`, with one primary reason ('TotalityReason'). The
reasons have a fixed precedence ('reasonRank'), and among reasons of the
same rank the first one in Core order wins, so the report is deterministic.

The checker classifies every binding of the module, including generated
ones such as record selectors, because user bindings call them. It reports
only user-written bindings.

Why recompute the call graph?
Type inference breaks binding cycles at explicit type signatures (see
Note [Polymorphic recursion] in GHC.Hs.Binds). A signed function in the
zonked AST therefore sits in its own singleton AbsBinds even when it calls
or is called by another top-level function. checkModuleTotality takes the
callees of each binding from the free variables of its desugared Core and
recomputes strongly connected components across all top-level bindings.

Why run pattern-match coverage privately?
In default compilations without -Wincomplete-patterns, the desugarer skips
exhaustiveness warnings in GHC.HsToCore.Pmc.reportWarnings. Conversely,
enabling -Wincomplete-patterns globally would fail under -Werror. Function
desugarBinding runs GHC's pattern-match checker on each binding in a private
DsM state with incomplete-pattern flags enabled and inspects the resulting
DsMessages in memory without emitting warnings. The same run gives the Core
that the classifier inspects.

The private check enables every exhaustiveness flag that GHC has for a match
context ('exhaustiveWarningFlag' in GHC.HsToCore.Pmc.Utils), including
-Wincomplete-patterns-rec-upd for record updates. It also removes the
COMPLETE sets of the module and of its imports ('ds_complete_matches'). GHC
does not verify a COMPLETE pragma, so the pragma is not evidence: with
`{-# COMPLETE A #-}` on `data T = A | B`, `f A = Zero` fails on `B`. The
check still knows the constructors of every data type
('vanillaCompleteMatchTC' in GHC.HsToCore.Pmc.Solver). A match on a pattern
synonym is then always incomplete.

When the check covers a binding, the `patError` calls in its Core are
unreachable, but only if the checker ran on every match of the binding
('allMatchesChecked'): it skips generated matches and some contexts.
Otherwise `patError` is an ordinary bottoming call.
-}

{- Note [Totality of desugared Core]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The classifier works on the desugared Core of each top-level binding, after
the simple optimiser ('totalitySimpleOpt'). Core is small and has no
syntactic sugar: guards, `where` and `let` helpers, `if`, multi-way `if`,
literals, records and `seq` are all ordinary Core. Agda, foetus and Rocq
also check elaborated core terms rather than source syntax.

Units and nodes. A unit is one strongly connected component of the
top-level bindings. Its nodes are the top-level members and every local
`let`, `letrec` or join point binding in them. A node that is bound to a
lambda has the lambda's value binders (dictionary and coercion binders
included) as its own parameters, also when casts separate the lambdas
('splitNodeRhs'). Another `let`-bound value is part of the node that binds
it, but a `letrec`-bound value is a node with no own parameter. A top-level
binding that is only a cast of another one, such as `f = f_inner |> co`
from the desugarer, stands for that one: a call of `f` is a call of
`f_inner`.

Lambda lifting. A local node that is defined inside node N takes the
parameters of N, as they are at the definition, before its own parameters.
A call of the local node passes these parameters unchanged. This is how
Agda gets where-functions: they are module-level functions with the module
parameters. So a helper that passes a captured subterm back to the enclosing
function, as in
    f (Succ n) acc = go acc where go a = f n (Succ a)
gives the call `go -> f` with `n` smaller than the parameter of `f`.

Patterns. Each node keeps one 'SizePat' for each of its parameters. A `case`
on a parameter, or on a variable inside a parameter's pattern, refines that
pattern in the alternative, as `bs_pats` does in GHC.Tc.Gen.SourceTable. A
case binder and a `let` of a variable are aliases. A cast does not change a
size.

Obligations. The walk visits every expression of a node and records these
violations:
  * a call of a bottoming identifier ('isDeadEndId', for example `error` and
    `undefined`; `typeError` of a deferred type error; `recConError` of a
    missing record field). `patError` counts only when the coverage check
    did not cover the binding; see Note [Advisory totality report];
  * a match on, or an application of, a constructor of a non-positive
    TyCon (see Note [Positivity through type families and indices]);
  * a cast whose source or target type reaches a non-positive TyCon. A
    newtype has no match or construction in Core, only a cast, so without
    this rule Curry's paradox through a newtype would pass;
  * any occurrence, as a call or as a value, of a binding or an import whose
    status is not total;
  * a foreign call, a primitive operation that can fail
    ('isTotalPrimOp'), and `unsafeEqualityProof`, `unsafeCoerce#`
    and the method of `WithDict`;
  * a dictionary or instance method whose instance is not verified as total
    (see Note [Totality of class instances and methods]). Equality evidence
    is a coercion, so it is total.

A TERMINATING pragma on a function does not waive the obligations above
(coverage, bottoming calls, non-positive datatypes, unsafe operations,
rewrite rules, or calls to unknown bindings). When every member of a
recursive SCC carries a TERMINATING pragma (or is a local binding inside one),
the checker skips the escaping-recursion and size-change tests for that SCC
and classifies the SCC as `total assuming TERMINATING`, recording its own
name and any transitive TERMINATING assumptions from its callees. Even when
size-change would prove termination, the pragma still records the assumption
(see Note [The TERMINATING pragma] in GHC.Tc.Gen.SourceTable). A certified
type-valued function with the pragma is likewise `total assuming TERMINATING`
when its coverage holds.

A call of a function-typed or dictionary-typed variable (a parameter, a
lambda-bound variable or a constructor field) is allowed: this is the
relative totality of Note [Advisory totality report]. Strict positivity
makes it sound: without it, a total argument is not well defined.

Termination. The walk records every call of a node of the unit, with the
caller's current patterns and the arguments. The nodes form SCCs. For a
cyclic SCC, the calls between its members give the graphs of the
size-change test, with the extended order and call contexts
(see Note [Size-change termination] in GHC.Tc.Gen.SizeChange). A member
that occurs as a value inside its own SCC, for example `size` in
`mapL size ts` inside `size`, escapes the call graph, so the SCC is not
total.

A function whose result is a type (a large elimination) has the runtime Core
`typeError "evaluated type expression"#`: its equations live only in its
source table. Such a function is total when GHC certified its equations as a
source table, because the certification checks that the equations
terminate (see Note [Certifying source equations from Core] in
GHC.Tc.Gen.SourceTable). The walk does not apply to its runtime Core, but
its coverage check does. A type-valued function without a certified table
is not total.
-}

-- | Totality classification for one binding.
-- See Note [Advisory totality report].
data TotalityStatus
  = Total !TotalityProvenance
    -- ^ Proven total by GHC's built-in checker or a totality-checking plugin.
  | TotalAssuming !TotalityAssumptions
    -- ^ Total assuming the recorded TERMINATING or TRUSTED pragmas.
  | TotalPendingBoot !TotalityProvenance !TotalityAssumptions ![Name]
    -- ^ Verified total except for unresolved @{-# SOURCE #-}@-imported
    -- dependencies. Treated as unknown inside the defining module and
    -- discharged by downstream modules against real @.hi@ interfaces.
    -- See Note [Deferred boot-import totality verdicts].
  | NotTotal !TotalityReason
    -- ^ Definitely partial or refuted (unconditional bottom, explicit
    -- PARTIAL pragma, or refuted by a totality-checking plugin).
  | UnknownTotality !TotalityReason
    -- ^ Could not verify totality.

-- | Extract the failure reason from a non-total, unknown, or pending-boot status.
statusReason :: TotalityStatus -> Maybe TotalityReason
statusReason (NotTotal r)                 = Just r
statusReason (UnknownTotality r)          = Just r
statusReason (TotalPendingBoot _ _ (n:_)) = Just (CallsSourceImport n)
statusReason (TotalPendingBoot _ _ [])    = Just UnsupportedBinding
statusReason _                            = Nothing

-- | Why a binding is not verified as total. See Note [Advisory totality report].
data TotalityReason
  = MissingCases !SDoc
    -- ^ The coverage check found an uncovered case
  | PartialSelector !Name
    -- ^ A field selector that some constructors do not have
  | CallsBottom !Name
    -- ^ A call of a function that diverges or raises an exception
  | DeferredTypeError
  | MissingRecordField
  | NonPositiveType !Name
    -- ^ A match, construction or cast at a non-positive datatype
  | EscapingRecursion !Name
    -- ^ A recursive function occurs as a value inside its own recursion
  | NoDecrease ![Name]
    -- ^ The size-change test found a cycle of calls without a decrease
  | TooManyGraphs
  | CallsNotTotal !Name !TotalityReason
    -- ^ A binding of this module that is not total
  | CallsUnclassified !Name
    -- ^ A binding of this module that the checker did not classify
  | CallsImported !Name !ReasonKind !(Maybe Name)
    -- ^ An imported function whose recorded verdict is not total
  | CallsSourceImport !Name
    -- ^ An imported function from a {-# SOURCE #-} import
  | CallsUnchecked !Name
    -- ^ An imported function without a totality verdict
  | CallsInstanceMethod !Name
  | UsesInstance !Type
    -- ^ A dictionary of this class constraint from an instance
  | ForeignCall !Name
  | UnsafePrimOp !Name
  | UnsafeId !Name
  | RuleHead
    -- ^ A rewrite rule of the module can replace the calls of the binding
  | UncheckedLargeElim
  | UnsupportedBinding
  | DeclaredPartial
    -- ^ Explicit PARTIAL pragma on the binding.
  | PluginRefuted !String !SDoc
    -- ^ A totality-checking plugin refuted totality with a diagnostic reason.

-- | The precedence of the reasons: the lowest rank is reported.
-- See Note [Advisory totality report].
reasonRank :: TotalityReason -> Int
reasonRank r = case r of
  PluginRefuted {}       -> 1
  MissingCases {}        -> 1
  PartialSelector {}     -> 1
  CallsBottom {}         -> 2
  DeferredTypeError      -> 2
  MissingRecordField     -> 2
  NonPositiveType {}     -> 3
  EscapingRecursion {}   -> 4
  NoDecrease {}          -> 5
  TooManyGraphs          -> 6
  CallsNotTotal {}       -> 7
  CallsUnclassified {}   -> 7
  CallsImported {}       -> 7
  CallsSourceImport {}   -> 8
  CallsUnchecked {}      -> 8
  CallsInstanceMethod {} -> 8
  UsesInstance {}        -> 8
  ForeignCall {}         -> 9
  UnsafePrimOp {}        -> 9
  UnsafeId {}            -> 9
  RuleHead               -> 6
  UncheckedLargeElim     -> 10
  UnsupportedBinding     -> 10
  DeclaredPartial        -> 10

instance Outputable TotalityStatus where
  ppr (Total CoreTotalityProv)        = text "total"
  ppr (Total (PluginTotalityProv ps)) =
    text "total" <+> parens (text "plugin" <+> brackets (pprWithCommas text ps))
  ppr (TotalAssuming ta) = text "total assuming" <+> pprTotalityAssumptions (quotes . ppr) ta
  ppr (TotalPendingBoot _ _ (n : _)) = text "unknown" <+> parens (ppr (CallsSourceImport n))
  ppr (TotalPendingBoot _ _ [])      = text "unknown" <+> parens (ppr UnsupportedBinding)
  ppr (NotTotal r)       = text "not total" <+> parens (ppr r)
  ppr (UnknownTotality r) = text "unknown" <+> parens (ppr r)

instance Outputable TotalityReason where
  ppr r = case r of
    MissingCases d        -> text "missing cases:" <+> d
    PartialSelector n     -> text "uses the partial field selector" <+> quotes (ppr n)
    CallsBottom n         -> text "calls" <+> quotes (ppr n)
    DeferredTypeError     -> text "deferred type error"
    MissingRecordField    -> text "a record construction leaves a field undefined"
    NonPositiveType n     -> text "uses the non-positive datatype" <+> quotes (ppr n)
    EscapingRecursion n   -> text "recursive function" <+> quotes (ppr n) <+> text "is used as a value"
    NoDecrease ns         -> text "recursion does not decrease:"
                               <+> hsep (punctuate (text " ->") (map (quotes . ppr) ns))
    TooManyGraphs         -> text "the size-change test exceeded" <+> int maxSctGraphs <+> text "call graphs"
    CallsNotTotal n inner -> text "calls" <+> quotes (ppr n) <> comma
                               <+> text "which is not total" <+> parens (nested inner)
    CallsUnclassified n   -> text "calls" <+> quotes (ppr n) <> comma <+> text "which is not checked"
    CallsImported n k c   -> text "calls" <+> quotes (ppr n) <> comma
                               <+> text "which is not total" <+> parens (pprReasonKind k c)
    CallsSourceImport n   -> text "calls" <+> quotes (ppr n)
                               <+> text "through a {-# SOURCE #-} import;"
                               <+> text "recursion across modules is not checked"
    CallsUnchecked n      -> text "calls" <+> quotes (ppr n)
                               <+> parens (pprModuleOf n <+> text "has no totality information")
    CallsInstanceMethod n -> text "calls the method" <+> quotes (ppr n)
                               <+> text "of an unchecked instance"
    UsesInstance ty       -> text "uses the unchecked instance" <+> quotes (ppr ty)
    ForeignCall n         -> text "calls the foreign function" <+> quotes (ppr n)
    UnsafePrimOp n        -> text "uses the primitive operation" <+> quotes (ppr n)
                               <+> text "which can fail"
    UnsafeId n            -> text "uses" <+> quotes (ppr n)
    RuleHead              -> text "a rewrite rule can replace its calls"
    UncheckedLargeElim    -> text "the type-level equations are not certified"
    UnsupportedBinding    -> text "the binding could not be desugared"
    DeclaredPartial       -> text "carries a PARTIAL pragma"
    PluginRefuted p msg   -> text "refuted by plugin" <+> quotes (text p) <> colon <+> msg
    where
      -- One level of a chain of reasons. See Note [Advisory totality report].
      nested (CallsNotTotal m _) = text "calls" <+> quotes (ppr m) <> comma <+> text "which is not total"
      nested inner             = ppr inner
      pprModuleOf n = case nameModule_maybe n of
        Just m  -> text "module" <+> quotes (ppr m)
        Nothing -> text "its module"

-- | The recorded reason of an imported function, one level deep.
-- See Note [Totality of imported functions].
pprReasonKind :: ReasonKind -> Maybe Name -> SDoc
pprReasonKind k culprit = case k of
  ReasonMissingCases       -> text "missing cases"
  ReasonPartialSelector    -> text "uses a partial field selector"
  ReasonCallsBottom        -> text "calls" <+> named
  ReasonDeferredTypeError  -> text "deferred type error"
  ReasonMissingRecordField -> text "a record construction leaves a field undefined"
  ReasonNonPositiveType    -> case culprit of
    Just n  -> text "uses the non-positive datatype" <+> quotes (ppr n)
    Nothing -> text "uses a non-positive datatype"
  ReasonEscapingRecursion  -> text "a recursive function is used as a value"
  ReasonNoDecrease         -> text "recursion does not decrease"
  ReasonTooManyGraphs      -> text "the size-change test exceeded" <+> int maxSctGraphs <+> text "call graphs"
  ReasonRuleHead           -> text "a rewrite rule can replace its calls"
  ReasonCallsNotTotal      -> text "calls" <+> named <> comma <+> text "which is not total"
  ReasonCallsUnchecked     -> text "calls" <+> named <> comma <+> text "which has no totality information"
  ReasonInstance           -> text "uses an unchecked or non-total instance"
  ReasonForeignCall        -> text "calls a foreign function"
  ReasonUnsafe             -> text "uses an unsafe operation"
  ReasonLargeElim          -> text "the type-level equations are not certified"
  ReasonUnsupported        -> text "the binding could not be checked"
  ReasonSourceImport       -> text "calls" <+> named <+> text "through a {-# SOURCE #-} import"
  ReasonPluginRefuted      -> text "refuted by a totality plugin"
  where
    named = maybe (text "a function") (quotes . ppr) culprit

-- | The name in a reason whose first source occurrence locates it.
reasonCulprit :: TotalityReason -> Maybe Name
reasonCulprit r = case r of
  PartialSelector n     -> Just n
  CallsBottom n         -> Just n
  NonPositiveType _     -> Nothing
  EscapingRecursion n   -> Just n
  NoDecrease (_ : n : _) -> Just n
  CallsNotTotal n _     -> Just n
  CallsUnclassified n   -> Just n
  CallsImported n _ _   -> Just n
  CallsSourceImport n   -> Just n
  CallsUnchecked n      -> Just n
  CallsInstanceMethod n -> Just n
  ForeignCall n         -> Just n
  UnsafePrimOp n        -> Just n
  UnsafeId n            -> Just n
  _                     -> Nothing

-- | Metadata for one top-level binding of the module.
data TopBinding = TopBinding
  { tbPolyId     :: !Id
  , tbName       :: !Name
  , tbSpan       :: !SrcSpan
  , tbOuterBind  :: !(Maybe (LHsBind GhcTc))
  , tbUser       :: !Bool
    -- ^ The user wrote it, so the report includes it
  }

-- | The private desugaring of one top-level binding.
-- See Note [Advisory totality report].
data BindingCore = BindingCore
  { bc_coverage :: !(Maybe TotalityReason)
  , bc_checked  :: Bool
    -- ^ The coverage check covered every match, so @patError@ is unreachable.
    -- Lazy: only a call of @patError@ needs it.
  , bc_pairs    :: ![(Id, CoreExpr)]
  }

{- Note [The TOTAL and PARTIAL pragmas]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Under DependentTypes, two per-binding pragmas complement {-# TERMINATING f #-}:

  * {-# TOTAL f #-} requires GHC to verify that f is total without relying on
    any TERMINATING pragma (directly or transitively). If f is classified as
    unknown or total assuming TERMINATING, GHC emits a compile error
    ('DsTotalPragmaFailed'), even when -Wnon-total and -Wnon-total-bindings
    are off.
  * {-# PARTIAL f #-} declares that f is intentionally partial. It suppresses
    -Wnon-total-bindings on f itself, while keeping f's actual verdict
    unchanged (not certified for type-level reduction, and recorded as
    non-total for callers and under -fwrite-totality). A caller annotated
    with {-# TOTAL g #-} that calls f still fails totality checking.

The renamer accepts both pragmas only at top level and records their names in
'tcg_total' and 'tcg_partial'. Neither pragma alters interface files.
-}

{- Note [The TRUSTED pragma]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Under DependentTypes, @{-# TRUSTED ... #-}@ marks an explicit totality or
positivity trust boundary without proving totality or strict positivity. It
has three forms:

  1. Per-binding (@{-# TRUSTED f #-}@): lets a top-level function or foreign
     import @f@ whose body cannot be verified (for example FFI, unsafe
     operations, or external primitives) be treated as total assuming
     @TRUSTED ('f')@, unless @f@ also carries @{-# PARTIAL f #-}@.
  2. Per-datatype (@{-# TRUSTED T #-}@): lets a local algebraic datatype @T@
     bypass strict positivity rejection while recording @T@ in
     'tcg_trusted_tcs' (and @ifAssumedTrusted = True@ in 'IfaceData'). Any
     datatype or function that depends on @T@ (directly, through a datatype
     field, through pattern matching or construction, or through a coercion
     cast) inherits @TRUSTED ('T')@.
  3. Whole-module (@module M {-# TRUSTED #-} (...) where@): recorded in
     'tcg_module_trusted'. Uniformly marks every top-level value binding,
     foreign import, default method, and local dictionary function in @M@
     (except bindings explicitly marked @{-# PARTIAL f #-}@) as total assuming
     @TRUSTED@. For datatypes, it uses a hybrid rule: any algebraic datatype
     in @M@ that fails strict positivity bypasses @-Wnon-positive-datatypes@
     and is added to 'tcg_trusted_tcs' (and serialized with
     @ifAssumedTrusted = True@), while genuinely strictly-positive datatypes
     remain clean and do not taint callers.

Because 'checkModuleTotality' discovers non-positive datatypes in a
@{-# TRUSTED #-}@ module after 'tcDataDefn' ties the 'TyCon'/'DataCon' knot,
local trusted datatypes are tracked in 'tcg_trusted_tcs' rather than by
mutating 'TyCon' after the knot. 'GHC.Iface.Make' reads 'tcg_trusted_tcs' when
setting 'ifAssumedTrusted', and 'GHC.IfaceToCore' sets 'algTcAssumedTrusted'
inside its knot when loading imported interfaces.

All @TRUSTED@ assumptions are strictly tracked: @{-# TOTAL f #-}@ fails when
@f@ or any transitive callee or datatype relies on @TERMINATING@ or @TRUSTED@,
and @GHC.CoreToStg@ never erases proof calls with 'VerdictTotalAssuming'.
@-Wtrusted-pragmas@ ('DsAssumedTrusted', @GHC-92845@) reports @TRUSTED@
modules, datatypes, bindings, and downstream callers; the standalone opt-in
group @-Wtotality-pragmas@ enables @-Wterminating-pragmas@ and
@-Wtrusted-pragmas@ together so @-Werror=totality-pragmas@ enforces zero
unchecked pragmas.
-}

{- Note [Sharing desugaring with totality checking]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Running 'desugarBinding' on every top-level binding repeats desugaring and
pattern-match coverage checking (PMC) across the whole module, more than
doubling compile time on pattern-heavy proof modules when totality checking
or -fwrite-totality is enabled.

When 'GHC.HsToCore.deSugar' knows that binding totality checking will run, it
enables the four exhaustiveness warning flags ('enableSharedPmcFlags') during
the single main 'initDs' pass (leaving rewrite rules and HPC flags untouched
so module Core is unchanged), filters out any newly enabled exhaustiveness
warnings from the user-facing messages ('filterUserDsMessages'), and passes
the resulting Core pairs and raw desugarer messages to 'checkModuleTotality'
in 'SharedDesugar'.

For each top-level binding @tb@, 'checkModuleTotality' reuses the shared Core
pair directly without calling 'initDs' when all six conditions hold:
  1. The shared desugar pass had no intrinsic desugaring errors and no
     incomplete-pattern diagnostic (including inside generated @SkipPmc@
     matches, checked in-place by 'pmcMatchesTotalityOnly' or discharged
     syntactically by 'isSyntacticallyExhaustiveMatches').
  2. @-fhpc@ is off.
  3. Either @-fenable-rewrite-rules@ is off, or @tb@ contains no list literal
     or list comprehension ('bs_list_rewrite' in 'scanBindForTotality').
  4. No incomplete-pattern diagnostic overlaps @tb@'s source span.
  5. @tb@'s patterns match no pattern synonym and no constructor/TyCon covered
     by any local or imported @COMPLETE@ pragma ('bs_uses_complete' in
     'scanBindForTotality').
  6. @tb@'s shared Core RHS does not reference any non-top-level helper binder
     emitted by the shared desugar pass (such as a @PatBind@ tuple scrutinee
     or shared monomorphic worker).

Any binding that fails one of these conditions falls back to private
'desugarBinding' (which clears 'ds_complete_matches', disables rewrite rules,
and unsets overlap and redundant-bang warnings), preserving exact verdicts and
diagnostics while skipping duplicate desugaring and PMC for the common case.
-}

-- | Pre-desugared Core and desugarer diagnostics from the module's main
-- desugaring pass. See Note [Sharing desugaring with totality checking].
data SharedDesugar = SharedDesugar
  { sd_binds               :: ![(Id, CoreExpr)]
  , sd_msgs                :: !(Messages DsMessage)
  , sd_skip_pmc_incomplete :: !Bool
  }

-- | Enable the four exhaustiveness warning flags for a shared desugar pass
-- without altering rewrite rules or HPC instrumentation.
-- See Note [Sharing desugaring with totality checking].
enableSharedPmcFlags :: DynFlags -> DynFlags
enableSharedPmcFlags dflags =
  foldl' wopt_set dflags
    [ Opt_WarnIncompletePatterns
    , Opt_WarnIncompleteUniPatterns
    , Opt_WarnIncompleteRecordSelectors
    , Opt_WarnIncompletePatternsRecUpd
    ]

-- | Remove exhaustiveness warnings that were only enabled for the shared
-- totality pass, preserving every diagnostic the user requested.
-- See Note [Sharing desugaring with totality checking].
filterUserDsMessages :: DynFlags -> Messages DsMessage -> Messages DsMessage
filterUserDsMessages orig_dflags =
  mkMessages . filterBag keep . getMessages
  where
    had_any_pmc = any (`wopt` orig_dflags)
      [ Opt_WarnIncompletePatterns
      , Opt_WarnIncompleteUniPatterns
      , Opt_WarnIncompletePatternsRecUpd
      , Opt_WarnOverlappingPatterns
      , Opt_WarnIncompleteRecordSelectors
      ]
    keep env = case errMsgDiagnostic env of
      DsNonExhaustivePatterns _ (ExhaustivityCheckType (Just flg)) _ _ _ ->
        wopt flg orig_dflags
      DsIncompleteRecordSelector {} ->
        wopt Opt_WarnIncompleteRecordSelectors orig_dflags
      DsMaxPmCheckModelsReached {} ->
        had_any_pmc
      _ -> True

-- | Analyze local datatypes and zonked top-level bindings, dumping totality
-- output when @-ddump-totality@ is set, and return any requested
-- @-Wnon-positive-datatypes@, @-Wnon-total-bindings@, or
-- @-Wterminating-pragmas@ warnings, any @TOTAL@ pragma failures, and, under
-- @-fwrite-totality@, the verdicts to record.
-- See Note [Advisory totality report], Note [The TOTAL and PARTIAL pragmas],
-- Note [Sharing desugaring with totality checking], and
-- Note [Totality verdicts in interfaces].
checkModuleTotality
  :: HscEnv -> TcGblEnv -> Maybe SharedDesugar
  -> IO (Messages DsMessage, NameEnv TotalityInfo)
checkModuleTotality hsc_env tcg_env mb_shared = do
  let dflags           = hsc_dflags hsc_env
      logger           = hsc_logger hsc_env
      this_mod         = tcg_semantic_mod tcg_env
      ptc              = initPromotionTickContext dflags
      name_ppr_ctx     = mkNamePprCtx ptc (hsc_unit_env hsc_env) (tcg_rdr_env tcg_env)
      diag_opts        = initDiagOpts dflags
      want_dump        = logHasDumpFlag logger Opt_D_dump_totality
      want_non_pos     = wopt Opt_WarnNonPositiveDatatypes dflags
      want_non_total   = wopt Opt_WarnNonTotalBindings dflags
      want_terminating = wopt Opt_WarnTerminatingPragmas dflags
      want_trusted     = wopt Opt_WarnTrustedPragmas dflags
      want_record      = gopt Opt_WriteTotality dflags
      mod_trusted_span = tcg_module_trusted tcg_env
      mod_trusted      = isJust mod_trusted_span

  eps <- hscEPS hsc_env
  asserted <- readIORef (tcg_terminating tcg_env)
  required_total <- readIORef (tcg_total tcg_env)
  declared_partial <- readIORef (tcg_partial tcg_env)
  trusted <- readIORef (tcg_trusted tcg_env)
  explicit_trusted_tcs <- readIORef (tcg_trusted_tcs tcg_env)
  let want_total_pragmas = not (isEmptyNameSet required_total)
  home_rules <- hugRulesBelow hsc_env (homeUnitId (hsc_home_unit hsc_env))
                  (GWIB (moduleName (tcg_mod tcg_env)) NotBoot)
  let units         = hsc_units hsc_env
      fam_envs      = (eps_fam_inst_env eps, tcg_fam_inst_env tcg_env)
      is_source_imp = sourceImported tcg_env
  local_pos_env <- mkPosFamEnv hsc_env tcg_env fam_envs is_source_imp (tcg_tcs tcg_env)
  let raw_local_non_pos = findNonPositiveDatatypes local_pos_env fam_envs this_mod explicit_trusted_tcs (tcg_tcs tcg_env)
      trusted_tcs
        | mod_trusted = explicit_trusted_tcs `unionNameSet` mkNameSet (map tyConName raw_local_non_pos)
        | otherwise   = explicit_trusted_tcs
      local_non_pos
        | mod_trusted = []
        | otherwise   = raw_local_non_pos
      non_pos_tcs   = filter isUserTyCon local_non_pos
  when (mod_trusted && not (null raw_local_non_pos)) $
    writeIORef (tcg_trusted_tcs tcg_env) trusted_tcs
  let local_tc_fam_cache = mkFamReachCache local_pos_env fam_envs (tcg_tcs tcg_env)
      local_tc_assumed_trusted = assumedTrustedDepsFn local_tc_fam_cache fam_envs trusted_tcs (tcg_tcs tcg_env)
      assumed_trusted_tcs =
        [ (tc, deps)
        | tc <- sortBy (\a b -> compareSpanAndName (nameSrcSpan (tyConName a)) (tyConName a)
                                                   (nameSrcSpan (tyConName b)) (tyConName b))
                       (filter (\tc -> isUserTyCon tc && isAlgDataTyCon tc) (tcg_tcs tcg_env))
        , let deps = local_tc_assumed_trusted tc
        , not (null deps)
        ]

  (all_results, verdicts) <-
    if want_non_total || want_terminating || want_trusted || want_dump || want_record || want_total_pragmas
      then do
        let tops           = sortBy compareTopBinding (collectTopBindings this_mod (tcg_binds tcg_env))
            pmc_hsc_env    = hscUpdateFlags enablePmcFlags hsc_env
            pmc_dflags     = hsc_dflags pmc_hsc_env
            opts           = initSimpleOpts pmc_dflags
            complete_names     = completeMatchNames (tcg_complete_match_env tcg_env ++ eps_complete_matches eps)
            has_local_complete = not (null (tcg_complete_match_env tcg_env))
        ev_pairs <- desugarEvBinds pmc_hsc_env tcg_env
        let base_top_set   = mkNameSet (map tbName tops ++ map (idName . fst) ev_pairs)
            shared_ctx     = prepareSharedDesugar dflags pmc_dflags opts base_top_set has_local_complete complete_names <$> mb_shared
            get_core tb    = case shared_ctx >>= (\f -> f tb) of
              Just bc -> pure bc
              Nothing -> desugarBinding pmc_hsc_env tcg_env tb
        cores <- mapM get_core tops
        eps_now <- hscEPS hsc_env
        let rule_env = emptyRuleEnv
              { re_home_rules    = home_rules
              , re_eps_rules     = eps_rule_base eps_now
              , re_visible_orphs = tcVisibleOrphanMods tcg_env
              }
            ev_entries =
              [ ( TopBinding
                    { tbPolyId    = b
                    , tbName      = idName b
                    , tbSpan      = nameSrcSpan (idName b)
                    , tbOuterBind = Nothing
                    , tbUser      = False
                    }
                , BindingCore
                    { bc_coverage = Nothing
                    , bc_checked  = True
                    , bc_pairs    = [(b, rhs)]
                    }
                )
              | (b, rhs) <- ev_pairs
              ]
            raw_entries  = zip tops cores ++ ev_entries
            rule_heads   = untrustedRuleHeads hsc_env tcg_env
            is_rewritten = mkUntrustedRulePredicate units this_mod rule_heads rule_env raw_entries
            is_rule_head v = idName v `elemNameSet` rule_heads || is_rewritten v
            raw_universe = nonDetEltsUniqSet $
              foldl' (\acc (_, bc) -> foldl' (\a (_, rhs) -> coreTyConsInto a rhs) acc (bc_pairs bc))
                     emptyUniqSet raw_entries
        pos_env <- mkPosFamEnv hsc_env tcg_env fam_envs is_source_imp (tcg_tcs tcg_env ++ raw_universe)
        let fam_cache    = mkFamReachCache pos_env fam_envs raw_universe
            scc_env      = computeDatatypeSccs fam_cache fam_envs raw_universe
            non_pos_fn   = nonPositiveTyCon pos_env fam_cache fam_envs this_mod
                             trusted_tcs (mkNameSet (map tyConName local_non_pos)) scc_env raw_universe
            assumed_trusted_fn = assumedTrustedDepsFn fam_cache fam_envs trusted_tcs raw_universe
            same_scc_fn  = sameInductiveScc fam_cache fam_envs non_pos_fn scc_env
            raw_rhss = mkNameEnv
              [ (idName b, (b, rhs))
              | (tb, bc) <- raw_entries, tbUser tb
              , (b, rhs) <- bc_pairs bc, idName b == tbName tb
              , not (is_rule_head b)
              ]
            cast_reason   = mkCastReason fam_cache fam_envs non_pos_fn raw_universe
            cast_assumed_trusted = mkCastAssumedTrusted fam_cache fam_envs assumed_trusted_fn raw_universe
            is_bad_co     = isJust . cast_reason
            raw_dfuns   = mkNameEnv
              [ (idName b, ldf)
              | (_, bc) <- raw_entries
              , (b, rhs) <- bc_pairs bc
              , not (is_rule_head b)
              , Just ldf <- [extractLocalDFun is_bad_co b rhs]
              ]
            local_dms   = mkNameEnv
              [ (idName b, ldm)
              | (_, bc) <- raw_entries
              , isNothing (bc_coverage bc)
              , bc_checked bc
              , (b, rhs) <- bc_pairs bc
              , not (is_rule_head b)
              , Just ldm <- [extractLocalDefault is_bad_co b rhs]
              ]
            ev_env      = acyclicDictEnv
              (ev_pairs ++ [ (b, rhs)
                           | (tb, bc) <- zip tops cores
                           , not (tbUser tb)
                           , (b, rhs) <- bc_pairs bc
                           , not (isDFunId b)
                           , isDictTy (idType b)
                           ])
            resolve_bc bc = bc
              { bc_pairs =
                  [ (b, resolveLocalDictOps is_bad_co is_rule_head ev_env raw_dfuns local_dms rhs)
                  | (b, rhs) <- bc_pairs bc
                  ]
              }
            entries     = [ (tb, resolve_bc bc) | (tb, bc) <- raw_entries ]
            local_dfuns = mkNameEnv
              [ (idName b, ldf)
              | (_, bc) <- entries
              , (b, rhs) <- bc_pairs bc
              , not (is_rule_head b)
              , Just ldf <- [extractLocalDFun is_bad_co b rhs]
              ]
            top_set  = mkNameSet (map (tbName . fst) entries)
            nodes    = [ DigraphNode e (tbName tb) (bindingCallees top_set bc)
                       | e@(tb, bc) <- entries ]
            sccs     = stronglyConnCompFromEdgedVerticesUniq nodes
            local_sc_wrappers = mkNameEnv
              [ (idName b, lsw)
              | AcyclicSCC (_, bc) <- sccs
              , isNothing (bc_coverage bc)
              , bc_checked bc
              , (b, rhs) <- bc_pairs bc
              , not (isDFunId b)
              , not (is_rule_head b)
              , Just lsw <- [extractLocalScWrapper is_bad_co b rhs]
              ]
        resolved_boot_infos <-
          resolveBootVerdicts hsc_env tcg_env eps_now units rule_heads rule_env is_source_imp ev_env entries
        let imported_totality v =
              fromMaybe (totalityInfo (idInfo v)) (lookupNameEnv resolved_boot_infos (idName v))
            dict_footprints = computeModuleDictFootprints this_mod is_rule_head is_source_imp imported_totality sccs
            -- Compute callback summaries in topological SCC order (before
            -- dictionary/method substitutions) so wrappers can forward a
            -- callback to an imported or strictly earlier local provider.
            -- See Note [Callback subterms in interfaces].
            callback_summaries = foldl' addSccSummaries emptyNameEnv sccs
              where
                addSccSummaries acc scc =
                  let lookup_helper v
                        | is_rule_head v = Nothing
                        | Just m_sum <- lookupNameEnv acc (idName v) = m_sum
                        | isExternalName (idName v)
                        , nameModule_maybe (idName v) /= Just this_mod
                        , not (is_source_imp (idName v))
                        , let info = imported_totality v
                        , TotalityFun (VerdictTotal CoreTotalityProv) <- info
                        = totalityCallbackSummary info
                        | otherwise = Nothing
                      new_entries =
                        [ (tbName tb, callbackSubtermSummary non_pos_fn lookup_helper b rhs)
                        | (tb, _) <- flattenSCC scc
                        , Just (b, rhs) <- [lookupNameEnv raw_rhss (tbName tb)]
                        ]
                  in extendNameEnvList acc new_entries
            effective_trusted
              | mod_trusted =
                  trusted `unionNameSet`
                    mkNameSet
                      [ tbName tb
                      | (tb, _) <- raw_entries
                      , not (tbName tb `elemNameSet` declared_partial)
                      ]
              | otherwise = trusted
            ctx      = ClassifyCtx
              { cc_this_mod  = this_mod
              , cc_word_bits = platformWordSizeInBits (targetPlatform dflags)
              , cc_fam_envs  = fam_envs
              , cc_non_pos   = non_pos_fn
              , cc_assumed_trusted_deps = assumed_trusted_fn
              , cc_same_scc  = same_scc_fn
              , cc_cast_reason = cast_reason
              , cc_cast_assumed_trusted = cast_assumed_trusted
              , cc_rule_heads = rule_heads
              , cc_rewritten  = is_rewritten
              , cc_source_import = is_source_imp
              , cc_imported_totality = imported_totality
              , cc_asserted   = asserted
              , cc_trusted    = effective_trusted
              , cc_declared_partial = declared_partial
              , cc_certified  = \n -> case lookupTypeEnv (tcg_type_env tcg_env) n of
                  Just (AnId v) | SourceTableId {} <- idDetails v -> True
                  _                                               -> False
              , cc_ev_env      = ev_env
              , cc_local_dfuns = local_dfuns
              , cc_local_sc_wrappers = local_sc_wrappers
              , cc_dict_footprints = dict_footprints
              , cc_callback_summary = \name -> fromMaybe Nothing
                  (lookupNameEnv callback_summaries name)
              }
            raw_plugins = catMaybes (mapPlugins (hsc_plugins hsc_env) totalityCheckPlugin)
            trusted_fords =
              [ ( TopBinding
                    { tbPolyId    = f_id
                    , tbName      = idName f_id
                    , tbSpan      = locA loc
                    , tbOuterBind = Nothing
                    , tbUser      = True
                    }
                , if idName f_id `elemNameSet` declared_partial
                    then NotTotal DeclaredPartial
                    else TotalAssuming (trustedAssumptions [idName f_id])
                )
              | L loc (ForeignImport { fd_name = L _ f_id }) <- tcg_fords tcg_env
              , mod_trusted || idName f_id `elemNameSet` trusted
              ]
            init_status_env = mkNameEnv [ (tbName tb, st) | (tb, st) <- trusted_fords ]
        (status_env, dfun_summaries) <-
          if null raw_plugins
            then pure (foldl' (classifyUnit ctx) (init_status_env, emptyNameEnv) sccs)
            else
              let imported_verdicts = collectImportedVerdicts imported_totality entries
              in withTotalityPlugins hsc_env raw_plugins $ \started ->
                   foldM (classifyUnitWithPlugins hsc_env tcg_env eps imported_verdicts ctx started)
                         (init_status_env, emptyNameEnv) sccs
        let results  =
              sortBy (\(a, _) (b, _) -> compareTopBinding a b) $
                trusted_fords ++
                [ (tb, fromMaybe (UnknownTotality UnsupportedBinding) (lookupNameEnv status_env (tbName tb)))
                | tb <- tops
                ]
            dm_rhss  = mkNameEnv
              [ (idName b, rhs)
              | (_, bc) <- entries
              , (b, rhs) <- bc_pairs bc
              , isDefaultMethodOcc (getOccName (idName b))
              ]
        -- Attach verified verdicts in memory only when requested by
        -- -fwrite-totality or TOTAL pragmas (never for warning flags such as
        -- -Wnon-total-bindings or -Wterminating-pragmas, or dump flags such as
        -- -ddump-totality), so warning and dump flags never alter code
        -- generation. Without -fwrite-totality, attach verdicts only to
        -- bindings explicitly marked with a TOTAL pragma. Interface files only
        -- serialize verdicts when -fwrite-totality is enabled.
        -- An internal failure must not stop the compilation: the module then
        -- records no verdicts. See Note [Totality verdicts in interfaces] and
        -- Note [Erasing proven-total zero-payload proofs] in GHC.CoreToStg.
        let attach_verdicts = want_record || want_total_pragmas
            should_attach tb =
              recordsVerdict (tbPolyId tb)
              && (want_record || tbName tb `elemNameSet` required_total)
        verdicts' <-
          if attach_verdicts && not (null results)
            then evaluate (forceVerdicts (mkNameEnv
                   [ (tbName tb, totalityInfoForBind ctx dfun_summaries dm_rhss (tbPolyId tb) status)
                   | (tb, status) <- results, should_attach tb ]))
                 `catch` \e -> case e of
                   Signal {} -> throwIO e
                   _         -> pure emptyNameEnv
            else pure emptyNameEnv
        return (results, verdicts')
      else return ([], emptyNameEnv)

  let binding_results = filter (tbUser . fst) all_results

  let locate tb r = case (reasonCulprit r, tbOuterBind tb) of
        (Just n, Just outer) | Just (RealSrcSpan sp _) <- occurrenceSpan n outer ->
          text "at" <+> int (srcSpanStartLine sp) <> colon <> int (srcSpanStartCol sp)
        _ -> empty
      pprResult tb status = case status of
        Total CoreTotalityProv        -> text "total"
        Total (PluginTotalityProv ps) ->
          text "total" <+> parens (text "plugin" <+> brackets (pprWithCommas text ps))
        TotalAssuming ta -> text "total assuming"
                              <+> pprTotalityAssumptions (quotes . ppr) ta
        TotalPendingBoot _ _ (n : _) ->
          let r = CallsSourceImport n
          in text "unknown" <+> parens (ppr r <+> locate tb r)
        TotalPendingBoot _ _ [] ->
          text "unknown" <+> parens (ppr UnsupportedBinding)
        NotTotal r        -> text "not total" <+> parens (ppr r <+> locate tb r)
        UnknownTotality r -> text "unknown" <+> parens (ppr r <+> locate tb r)

  if want_dump
    then do
      let tc_lines =
            [ text "datatype" <+> ppr (getOccName (tyConName tc)) <> colon <+> text "non-positive"
            | tc <- non_pos_tcs
            ] ++
            [ text "datatype" <+> ppr (getOccName (tyConName tc)) <> colon
                <+> text "positive assuming TRUSTED" <+> parens (pprWithCommas (quotes . ppr) deps)
            | (tc, deps) <- assumed_trusted_tcs
            ]
          bind_lines =
            [ ppr (getOccName (tbName tb)) <> colon <+> pprResult tb status
            | (tb, status) <- binding_results
            ]
      -- The user style prints the names as the warnings do.
      putDumpFileMaybe' logger name_ppr_ctx Opt_D_dump_totality "Totality" FormatText
                        (withPprStyle (mkUserStyle name_ppr_ctx AllTheWay)
                                      (vcat (tc_lines ++ bind_lines)))
    else return ()

  let non_pos_msgs
        | want_non_pos =
            foldr
              (\tc acc ->
                let nm = tyConName tc
                in mkMsgEnvelope diag_opts (nameSrcSpan nm) name_ppr_ctx (DsNonPositiveDatatype nm)
                     `addMessage` acc)
              emptyMessages
              non_pos_tcs
        | otherwise = emptyMessages

      non_total_msgs
        | want_non_total =
            foldr
              (\(tb, status) acc -> case statusReason status of
                Just r
                  | not (tbName tb `elemNameSet` declared_partial)
                  , not (tbName tb `elemNameSet` required_total) ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsNonTotalBinding (tbName tb) (ppr r <+> locate tb r))
                        `addMessage` acc
                _ -> acc)
              non_pos_msgs
              binding_results
        | otherwise = non_pos_msgs

      total_pragma_msgs
        | want_total_pragmas =
            foldr
              (\(tb, status) acc ->
                if tbName tb `elemNameSet` required_total
                  then case status of
                    _
                      | tbName tb `elemNameSet` declared_partial ->
                          mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                            (DsTotalPragmaFailed (tbName tb)
                              (text "also carries a PARTIAL pragma"))
                            `addMessage` acc
                    Total _ -> acc
                    TotalAssuming ta ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb)
                          (text "relies on"
                            <+> pprTotalityAssumptions (quotes . ppr) ta))
                        `addMessage` acc
                    TotalPendingBoot _ _ (n : _) ->
                      let r = CallsSourceImport n
                      in mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                           (DsTotalPragmaFailed (tbName tb) (ppr r <+> locate tb r))
                           `addMessage` acc
                    TotalPendingBoot _ _ [] ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb) (ppr UnsupportedBinding))
                        `addMessage` acc
                    NotTotal r ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb) (ppr r <+> locate tb r))
                        `addMessage` acc
                    UnknownTotality r ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb) (ppr r <+> locate tb r))
                        `addMessage` acc
                  else acc)
              non_total_msgs
              binding_results
        | otherwise = non_total_msgs

      term_pragma_msgs
        | want_terminating =
            foldr
              (\(tb, status) acc -> case status of
                TotalAssuming ta
                  | Just ns <- taTerminating ta ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsAssumedTermination (tbName tb) ns Nothing)
                        `addMessage` acc
                _
                  | Just r <- statusReason status
                  , tbName tb `elemNameSet` asserted ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsAssumedTermination (tbName tb) [tbName tb]
                          (Just (ppr r <+> locate tb r)))
                        `addMessage` acc
                _ -> acc)
              total_pragma_msgs
              binding_results
        | otherwise = total_pragma_msgs

      mod_trusted_msgs
        | want_trusted
        , Just sp <- mod_trusted_span =
            mkMsgEnvelope diag_opts sp name_ppr_ctx
              (DsAssumedTrusted (TrustedModule (moduleName this_mod)) [] Nothing)
              `addMessage` term_pragma_msgs
        | otherwise = term_pragma_msgs

      trusted_tc_msgs
        | want_trusted =
            foldr
              (\(tc, deps) acc ->
                let nm = tyConName tc
                in mkMsgEnvelope diag_opts (nameSrcSpan nm) name_ppr_ctx
                     (DsAssumedTrusted (TrustedTyCon nm) deps Nothing)
                     `addMessage` acc)
              mod_trusted_msgs
              assumed_trusted_tcs
        | otherwise = mod_trusted_msgs

      all_msgs
        | want_trusted =
            foldr
              (\(tb, status) acc -> case status of
                TotalAssuming ta
                  | Just ns <- taTrusted ta ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsAssumedTrusted (TrustedBinding (tbName tb)) ns Nothing)
                        `addMessage` acc
                _
                  | Just r <- statusReason status
                  , tbName tb `elemNameSet` trusted ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsAssumedTrusted (TrustedBinding (tbName tb)) [tbName tb]
                          (Just (ppr r <+> locate tb r)))
                        `addMessage` acc
                _ -> acc)
              trusted_tc_msgs
              binding_results
        | otherwise = trusted_tc_msgs

  return (all_msgs, verdicts)
  where
    isUserTyCon tc =
      let nm = tyConName tc
      in not (isDerivedOccName (getOccName nm)) && not (isGeneratedSrcSpan (nameSrcSpan nm))

{- Note [Totality verdicts in interfaces]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Under -fwrite-totality, a module records the verdict of each of its
top-level bindings in the interface, so that an importing module can use
it. The flag is off by default, also under -XDependentTypes: ordinary
modules do not pay for totality analysis or store extra interface entries
unless they opt in. When enabled, the pass shares the module's desugaring
and pattern-match check (see Note [Sharing desugaring with totality checking]).
hs-boot and hsig files record nothing.

The verdict is the 'TotalityInfo' field of the IdInfo of the binder
('totalityInfoForBind'). The desugarer sets it on the top-level binders, and
'trimId' and 'tidyTopIdInfo' in GHC.Iface.Tidy keep it, also at -O0. A
typecheck-only module copies it into its type environment
('copyTotalityVerdicts'). The interface stores it in the field
'ifIdTotality' of 'IfaceId'. Dictionary functions record per-field verdicts
('TotalityDFunInfo') and default methods record their verdict and dictionary
selections ('TotalityDefault'); see Note [Totality of class instances and methods].

Stability:
  * A verdict contains either a reason kind with at most one external Name or
    a deterministically sorted list of external assumed TERMINATING Names. It
    contains no source span, no pattern and no Unique, so the interface is
    deterministic and a change of layout does not change it.
  * An 'IfaceId' with 'TotalityUnchecked' has the same bytes as before the
    field existed: the field changes the tag of the declaration only when
    it is present. So a module without -XDependentTypes and without
    -fwrite-totality keeps the same interface.
  * The field is part of the declaration, so its ABI hash includes it: a
    client of `f` recompiles when the verdict of `f` changes. The names in
    a verdict are free names of the declaration ('freeNamesIfDecl'), so the
    fingerprint of a function that its own verdict names, such as a
    recursion that does not decrease, is computed in a recursive group.
    The flag changes the flag hash (GHC.Iface.Recomp.Flags), because it
    changes the interface.

An internal failure of the check must not stop a compilation that did not
ask for the check: the module then records no verdicts.
-}

-- | Convert one classification status into a serializable interface verdict.
verdictOf :: TotalityStatus -> TotalityVerdict
verdictOf (Total p)          = VerdictTotal p
verdictOf (TotalAssuming ta) =
  VerdictTotalAssuming (filterTotalityAssumptions isExternalName ta)
verdictOf (TotalPendingBoot p ta bs) =
  case filter isExternalName bs of
    []  -> VerdictUnknown ReasonSourceImport Nothing
    bs' -> VerdictTotalPendingBoot p (filterTotalityAssumptions isExternalName ta) bs'
verdictOf (NotTotal r)       =
  VerdictNotTotal (reasonKind r) (mfilter isExternalName (recordedCulprit r))
verdictOf (UnknownTotality r) =
  VerdictUnknown (reasonKind r) (mfilter isExternalName (recordedCulprit r))

-- | The verdict to record for a classified external binding.
-- See Note [Totality verdicts in interfaces],
-- Note [Totality of class instances and methods], and
-- Note [Per-method dictionary totality footprints].
totalityInfoForBind
  :: ClassifyCtx
  -> NameEnv LocalDFunSummary
  -> NameEnv CoreExpr
  -> Id
  -> TotalityStatus
  -> TotalityInfo
totalityInfoForBind ctx dfun_summaries dm_rhss v status
  | isDFunId v = case lookupNameEnv dfun_summaries (idName v) of
      Just lds -> lds_info lds
      Nothing  -> TotalityFun (verdictOf status)
  | isDefaultMethodOcc (getOccName (idName v)) =
      let sels = lookupNameEnv dm_rhss (idName v) >>= defaultMethodSelections
      in TotalityDefault (verdictOf status) sels
  | otherwise =
      let cb_summary = case status of
            Total CoreTotalityProv -> cc_callback_summary ctx (idName v)
            _                      -> Nothing
          dict_fp = fromMaybe [] (lookupNameEnv (cc_dict_footprints ctx) (idName v))
      in totalityFunWithSummaries (verdictOf status) cb_summary dict_fp

{- Note [Per-method dictionary totality footprints]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A polymorphic function that takes a class dictionary parameter often projects
only a subset of the dictionary's methods (for example, @fromIntegral@ projects
only @toInteger@ from @Integral@ and @fromInteger@ from @Num@; @subtract@
projects only @(-)@ from @Num@). Passing a dictionary whose other methods are
partial or unverified must not taint callers that never invoke those methods.

1. Function footprints ('DictParamFootprint').
   In topological SCC order, 'computeModuleDictFootprints' walks the Core body
   of each top-level binding and records, for each class-dictionary value
   parameter slot, a conservative 'DictUsage':
     * A direct class selector application @sel d args@ records the projected
       field index (in 'classAllSelIds' order). Nested superclass projections
       (inline or via non-recursive @let@ bindings) extend the projection path
       up to 'maxDictUsageDepth'.
     * A call to an earlier local or imported rule-free function with a known
       footprint composes the callee's slot usage onto the argument's path
       (after verifying the class matches).
     * Calls between members of the same SCC propagate usage through a bounded
       least fixpoint.
     * Any other occurrence of the dictionary (returning it, storing it in a
       constructor, scrutinising it in a @case@, casting it, or passing it to a
       lambda, unknown function, or rule head) collapses its usage to
       'DictWhole'.
   Slots with 'DictWhole' are omitted from 'DictParamFootprint'; unused
   dictionary slots are recorded explicitly as @DictFields []@.

2. Dictionary-function summaries ('TotalityDFunInfo').
   Immediately after classifying each SCC, 'buildLocalDFunSummary' builds a
   'LocalDFunSummary' for every local dictionary function in that SCC:
     * The DFun's own verdict records DFun-level failures (recursion,
       non-positivity, rewrite rules, missing cases, or plugin refutation), so
       even an unused dictionary parameter still rejects an invalid DFun.
     * Each field records its own verdict and how it uses the DFun's own
       context-dictionary parameters ('DFunField').
     * A superclass field backed by a parameter projection records
       'DFunParamField', and a superclass field backed by a known DFun
       application records 'DFunSuperField' with composed per-field summaries
       (omitted when the superclass is already unconditionally total with no
       context parameters).

3. Call-site checking ('walkDictArg').
   When 'walkHead' visits a direct class selector or a rule-free call to a
   verified-total (or @TERMINATING@-assumed) function with no head cast, it
   checks each dictionary argument against its required 'DictUsage'. If the
   argument resolves (through acyclic evidence bindings, local dictionary lets,
   and superclass selectors, without stripping casts) to a checked local or
   imported DFun, only the required fields and their transitive context-dict
   requirements are checked. Any non-DFun argument, unchecked DFun, rule head,
   cast, or escaping usage falls back conservatively to the full 'walkExpr'.
-}

-- | Precomputed per-field summary of a local dictionary function, built
-- immediately after its SCC is classified so later SCCs in the same module
-- can check per-method dictionary footprints without losing internal culprit
-- names in diagnostics.
data LocalDFunSummary = LocalDFunSummary
  { lds_info          :: !TotalityInfo
  , lds_own_reason    :: !(Maybe TotalityReason)
  , lds_field_reasons :: ![Maybe TotalityReason]
  }

-- | Non-recursive local superclass helper ($cp...) whose body builds or
-- projects a superclass dictionary without unsafe coercions.
data LocalScWrapper = LocalScWrapper
  { lsw_bndrs :: ![Var]
  , lsw_body  :: !CoreExpr
  , lsw_cos   :: ![Coercion]
  }

-- | Strip outer source ticks without stripping casts.
stripTicksOnly :: CoreExpr -> CoreExpr
stripTicksOnly (Tick _ inner) = stripTicksOnly inner
stripTicksOnly e              = e

-- | Collect outer value-level lambda parameters (including dictionaries and
-- coercions, excluding type binders) without stripping outer casts.
collectDictParams :: CoreExpr -> ([Id], CoreExpr)
collectDictParams rhs = case stripTicksOnly rhs of
  Lam b body ->
    let (params, rest) = collectDictParams body
    in (if isId b then b : params else params, rest)
  body -> ([], body)

-- | Extract the class dictionary parameter slots from a Core value parameter list.
dictSlotsOf :: [Id] -> [(Int, Id, Class)]
dictSlotsOf params =
  [ (i, p, cls)
  | (i, p) <- zip [0 :: Int ..] params
  , isNonCoVarId p
  , Just (cls, _) <- [getClassPredTys_maybe (idType p)]
  , classKey cls /= withDictClassKey
  ]

-- | Look up the class expected at zero-based Core value-argument slot @target@
-- of a function type (matching 'filter isId' and 'filter isValArg').
paramClassOf :: Type -> Int -> Maybe Class
paramClassOf ty0 target = go 0 ty0
  where
    go !idx ty = case coreFullView ty of
      ForAllTy _ _ res -> go idx res
      FunTy { ft_arg = arg, ft_res = res }
        | idx == target -> check_cls arg
        | otherwise     -> go (idx + 1) res
      DepFunTy _ bndr res
        | idx == target -> check_cls (varType bndr)
        | otherwise     -> go (idx + 1) res
      DepDictTy d res
        | idx == target -> check_cls (varType d)
        | otherwise     -> go (idx + 1) res
      _ -> Nothing

    check_cls arg = case getClassPredTys_maybe arg of
      Just (cls, _) | classKey cls /= withDictClassKey -> Just cls
      _                                                -> Nothing

-- | Match an expression that is a tracked dictionary parameter or a bounded
-- chain of rule-free superclass projections applied to one (without stripping
-- casts).
matchDictArg
  :: (Id -> Bool)
  -> VarEnv (Int, [Int], Class)
  -> CoreExpr
  -> Maybe (Int, [Int], Class)
matchDictArg is_rule_head env expr = case stripTicksOnly expr of
  Var x -> lookupVarEnv env x
  e@App {}
    | (fun, args) <- collectArgs e
    , Var sel <- stripTicksOnly fun
    , Just cls <- isClassOpId_maybe sel
    , classKey cls /= withDictClassKey
    , not (is_rule_head sel)
    , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
    , [inner_d] <- filter isValArg args
    , Just (slot, path, d_cls) <- matchDictArg is_rule_head env inner_d
    , cls == d_cls
    , length path < maxDictUsageDepth
    , Just (res_cls, _) <- getClassPredTys_maybe (exprType e)
    , classKey res_cls /= withDictClassKey
    -> Just (slot, path ++ [sel_idx], res_cls)
  _ -> Nothing

-- | Walk a Core expression to collect direct dictionary usages on tracked
-- parameter slots and same-SCC forwarding edges.
-- See Note [Per-method dictionary totality footprints].
exprDictUsage
  :: (Id -> Bool)
  -> (Id -> Maybe DictParamFootprint)
  -> NameEnv (Int, [(Int, Class)])
  -> VarEnv (Int, [Int], Class)
  -> IntMap.IntMap DictUsage
  -> CoreExpr
  -> (IntMap.IntMap DictUsage, [(Int, [Int], Int, Int)])
exprDictUsage is_rule_head lookup_fp scc_targets env0 init_usage expr0 =
  go env0 (init_usage, []) expr0
  where
    addUsage slot u (um, es) =
      (IntMap.insertWith mergeDictUsage slot u um, es)

    addEdge edge (um, es) = (um, edge : es)

    go :: VarEnv (Int, [Int], Class)
       -> (IntMap.IntMap DictUsage, [(Int, [Int], Int, Int)])
       -> CoreExpr
       -> (IntMap.IntMap DictUsage, [(Int, [Int], Int, Int)])
    go env acc expr = case expr of
      Lit _      -> acc
      Type _     -> acc
      Coercion _ -> acc
      Var x
        | Just (slot, path, _) <- lookupVarEnv env x
        -> addUsage slot (nestPathUsage path DictWhole) acc
        | otherwise -> acc
      Tick _ e   -> go env acc e
      Cast e _   -> go env acc e
      Pack _ _ e -> go env acc e
      Lam b body -> go (delVarEnv env b) acc body
      Unpack tv x pkg body ->
        let acc1 = go env acc pkg
        in go (delVarEnvList env [tv, x]) acc1 body
      Case scrut b _ alts ->
        let acc1 = go env acc scrut
            goAlt a (Alt _ bs rhs) = go (delVarEnvList env (b : bs)) a rhs
        in foldl' goAlt acc1 alts
      Let (NonRec b r) body -> bindArg env acc b r body
      Let (Rec prs) body ->
        let env' = delVarEnvList env (map fst prs)
            acc1 = foldl' (\a (_, r) -> go env' a r) acc prs
        in go env' acc1 body
      App {} ->
        let (fun, args) = collectArgs expr
            val_args    = filter isValArg args
        in case stripTicksOnly fun of
             Var sel
               | Just cls <- isClassOpId_maybe sel
               , classKey cls /= withDictClassKey
               , not (is_rule_head sel)
               , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
               , d_arg : rest <- val_args
               , Just (slot, path, d_cls) <- matchDictArg is_rule_head env d_arg
               , cls == d_cls ->
                   let acc1 = addUsage slot (nestPathUsage (path ++ [sel_idx]) DictWhole) acc
                   in foldl' (go env) acc1 rest
             Var g
               | not (is_rule_head g)
               , Just (dst_idx, dst_slots) <- lookupNameEnv scc_targets (idName g) ->
                   foldl' (stepSccArg env dst_idx dst_slots) acc (zip [0 :: Int ..] val_args)
               | not (is_rule_head g)
               , Just fp_g <- lookup_fp g ->
                   foldl' (stepKnownArg env g fp_g) acc (zip [0 :: Int ..] val_args)
             Lam b inner
               | arg : rest <- args ->
                   bindArg env acc b arg (mkApps inner rest)
             _ ->
               let acc1 = go env acc fun
               in foldl' (go env) acc1 args

    bindArg env acc b r body
      | isId b
      , isValArg r
      , Just info <- matchDictArg is_rule_head env r =
          go (extendVarEnv env b info) acc body
      | otherwise =
          let acc1 = go env acc r
          in go (delVarEnv env b) acc1 body

    stepSccArg env dst_idx dst_slots acc (j, arg_j)
      | Just (slot, path, d_cls) <- matchDictArg is_rule_head env arg_j
      , Just dst_cls <- lookup j dst_slots
      , d_cls == dst_cls =
          addEdge (slot, path, dst_idx, j) acc
      | otherwise = go env acc arg_j

    stepKnownArg env g fp_g acc (j, arg_j) =
      let u_j = lookupDictUsage fp_g j
      in case matchDictArg is_rule_head env arg_j of
           Just (slot, path, d_cls)
             | u_j /= DictWhole
             , paramClassOf (idType g) j == Just d_cls ->
                 addUsage slot (nestPathUsage path u_j) acc
           _ -> go env acc arg_j

-- | Convert a slot-usage map into a canonical 'DictParamFootprint' (omitting
-- 'DictWhole' entries).
dictUsageMapToFootprint :: IntMap.IntMap DictUsage -> DictParamFootprint
dictUsageMapToFootprint mp =
  [ (slot, u) | (slot, u) <- IntMap.toAscList mp, u /= DictWhole ]

-- | Compute per-parameter dictionary footprints for all top-level bindings in
-- topological SCC order.
-- See Note [Per-method dictionary totality footprints].
computeModuleDictFootprints
  :: Module
  -> (Id -> Bool)
  -> (Name -> Bool)
  -> (Id -> TotalityInfo)
  -> [SCC (TopBinding, BindingCore)]
  -> NameEnv DictParamFootprint
computeModuleDictFootprints this_mod is_rule_head is_source_imp imported_totality =
  foldl' addScc emptyNameEnv
  where
    addScc acc scc =
      let lookup_fp v
            | is_rule_head v = Nothing
            | Just fp <- lookupNameEnv acc (idName v) = Just fp
            | isExternalName (idName v)
            , nameModule_maybe (idName v) /= Just this_mod
            , not (is_source_imp (idName v))
            , let info = imported_totality v
            , isTotalOrAssumingInfo info
            , let fp = totalityDictFootprint info
            , not (null fp)
            = Just fp
            | otherwise = Nothing

          raw_binds = dedupByName emptyNameSet
            [ (b, rhs)
            | (_, bc) <- flattenSCC scc
            , (b, rhs) <- bc_pairs bc
            , not (isDFunId b)
            , not (is_rule_head b)
            ]

          analyzed =
            [ (idx, b, rhs, params, body, dictSlotsOf params)
            | (idx, (b, rhs)) <- zip [0 :: Int ..] raw_binds
            , let (params, body) = collectDictParams rhs
            ]

          scc_targets = mkNameEnv
            [ (idName b, (idx, [ (i, cls) | (i, _, cls) <- dslots ]))
            | (idx, b, _, _, _, dslots) <- analyzed
            , not (null dslots)
            ]

          (init_state, all_edges, alias_fps) = foldl' collectMember (IntMap.empty, [], []) analyzed

          collectMember (st, es, aliases) (idx, b, rhs, params, body, dslots)
            | null dslots =
                case matchTrivialAlias lookup_fp b params rhs of
                  Just fp -> (st, es, (idName b, fp) : aliases)
                  Nothing -> (st, es, aliases)
            | otherwise =
                let env0 = mkVarEnv [ (p, (i, [], cls)) | (i, p, cls) <- dslots ]
                    um0  = IntMap.fromList [ (i, DictFields []) | (i, _, _) <- dslots ]
                    (um1, local_edges) = exprDictUsage is_rule_head lookup_fp scc_targets env0 um0 body
                    tagged_edges = [ (idx, s, p, d, ds) | (s, p, d, ds) <- local_edges ]
                in (IntMap.insert idx um1 st, tagged_edges ++ es, aliases)

          solved = runFixpoint 256 init_state all_edges
          new_fps = case solved of
            Nothing -> alias_fps
            Just final_state ->
              alias_fps ++
              [ (idName b, fp)
              | (idx, b, _, _, _, dslots) <- analyzed
              , not (null dslots)
              , Just um <- [IntMap.lookup idx final_state]
              , let fp = dictUsageMapToFootprint um
              , not (null fp)
              ]
      in extendNameEnvList acc new_fps

    dedupByName _ [] = []
    dedupByName seen (p@(b, _) : rest)
      | idName b `elemNameSet` seen = dedupByName seen rest
      | otherwise                   = p : dedupByName (extendNameSet seen (idName b)) rest

    matchTrivialAlias lookup_fp b params rhs
      | null params
      , (fun, args) <- collectArgs (stripTicksOnly rhs)
      , Var g <- stripTicksOnly fun
      , not (any isValArg args)
      , not (is_rule_head g)
      , Just fp_g <- lookup_fp g
      , all (\(slot, _) -> paramClassOf (idType b) slot == paramClassOf (idType g) slot) fp_g
      = Just fp_g
      | otherwise = Nothing

    runFixpoint :: Int
                -> IntMap.IntMap (IntMap.IntMap DictUsage)
                -> [(Int, Int, [Int], Int, Int)]
                -> Maybe (IntMap.IntMap (IntMap.IntMap DictUsage))
    runFixpoint 0 _ _ = Nothing
    runFixpoint fuel state edges =
      let (changed, state') = foldl' stepEdge (False, state) edges
      in if changed
           then runFixpoint (fuel - 1) state' edges
           else Just state'

    stepEdge (changed, state) (src_idx, src_slot, path, dst_idx, dst_slot) =
      let dst_u  = maybe DictWhole (IntMap.findWithDefault DictWhole dst_slot) (IntMap.lookup dst_idx state)
          pushed = nestPathUsage path dst_u
          src_um = IntMap.findWithDefault IntMap.empty src_idx state
          old_u  = IntMap.findWithDefault DictWhole src_slot src_um
          new_u  = mergeDictUsage old_u pushed
      in if new_u == old_u
           then (changed, state)
           else (True, IntMap.insert src_idx (IntMap.insert src_slot new_u src_um) state)

isTotalOrAssumingInfo :: TotalityInfo -> Bool
isTotalOrAssumingInfo (TotalityFun (VerdictTotal _))         = True
isTotalOrAssumingInfo (TotalityFun (VerdictTotalAssuming _)) = True
isTotalOrAssumingInfo _                                      = False

isTotalOrAssumingStatus :: TotalityStatus -> Bool
isTotalOrAssumingStatus (Total _)         = True
isTotalOrAssumingStatus (TotalAssuming _) = True
isTotalOrAssumingStatus _                 = False

-- | Combine two verdicts conservatively.
combineTwoVerdicts :: TotalityVerdict -> TotalityVerdict -> TotalityVerdict
combineTwoVerdicts (VerdictTotal p1) (VerdictTotal p2) =
  VerdictTotal (mergeTotalityProv p1 p2)
combineTwoVerdicts (VerdictTotal _) (VerdictTotalAssuming ta) =
  VerdictTotalAssuming ta
combineTwoVerdicts (VerdictTotalAssuming ta) (VerdictTotal _) =
  VerdictTotalAssuming ta
combineTwoVerdicts (VerdictTotalAssuming ta1) (VerdictTotalAssuming ta2) =
  VerdictTotalAssuming (mergeTotalityAssumptions ta1 ta2)
combineTwoVerdicts (VerdictTotal p1) (VerdictTotalPendingBoot p2 ta2 bs2) =
  VerdictTotalPendingBoot (mergeTotalityProv p1 p2) ta2 bs2
combineTwoVerdicts (VerdictTotalPendingBoot p1 ta1 bs1) (VerdictTotal p2) =
  VerdictTotalPendingBoot (mergeTotalityProv p1 p2) ta1 bs1
combineTwoVerdicts (VerdictTotalAssuming ta1) (VerdictTotalPendingBoot p2 ta2 bs2) =
  VerdictTotalPendingBoot p2 (mergeTotalityAssumptions ta1 ta2) bs2
combineTwoVerdicts (VerdictTotalPendingBoot p1 ta1 bs1) (VerdictTotalAssuming ta2) =
  VerdictTotalPendingBoot p1 (mergeTotalityAssumptions ta1 ta2) bs1
combineTwoVerdicts (VerdictTotalPendingBoot p1 ta1 bs1) (VerdictTotalPendingBoot p2 ta2 bs2) =
  VerdictTotalPendingBoot (mergeTotalityProv p1 p2)
                          (mergeTotalityAssumptions ta1 ta2)
                          (nubSortNames (bs1 ++ bs2))
combineTwoVerdicts v1@(VerdictNotTotal _ _) _ = v1
combineTwoVerdicts _ v2@(VerdictNotTotal _ _) = v2
combineTwoVerdicts v1@(VerdictUnknown _ _) _  = v1
combineTwoVerdicts _ v2@(VerdictUnknown _ _)  = v2

-- | Extract a local non-recursive superclass helper ($cp...) whose body has no
-- unsafe outer coercions.
extractLocalScWrapper :: (Coercion -> Bool) -> Id -> CoreExpr -> Maybe LocalScWrapper
extractLocalScWrapper is_bad_co b rhs
  | Just _ <- getClassPredTys_maybe (dfunHead (idType b))
  , let (rhs_cos, bndrs, body) = splitNodeRhs rhs
  , not (any is_bad_co rhs_cos)
  = Just (LocalScWrapper bndrs body rhs_cos)
  | otherwise = Nothing

-- | Build per-field verdicts, parameter footprints, and superclass summaries
-- for a local dictionary function immediately after its SCC is classified.
-- See Note [Totality of class instances and methods] and
-- Note [Per-method dictionary totality footprints].
buildLocalDFunSummary
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFunSummary
  -> LocalDFun
  -> TotalityStatus
  -> LocalDFunSummary
buildLocalDFunSummary ctx status_env dfun_summaries ldf status
  | Just r <- statusReason status, isDFunOwnFailure r =
      let v = verdictOf status
          n = length (ldf_fields ldf)
      in LocalDFunSummary
           { lds_info          = TotalityDFunInfo v (replicate n (DFunField v []))
           , lds_own_reason    = Just r
           , lds_field_reasons = replicate n (Just r)
           }
  | otherwise =
      let own_v = case status of
            Total (PluginTotalityProv ps) -> VerdictTotal (PluginTotalityProv ps)
            _ | idName dfun `elemNameSet` cc_trusted ctx ->
                  VerdictTotalAssuming (filterTotalityAssumptions isExternalName (trustedAssumptions [idName dfun]))
              | idName dfun `elemNameSet` cc_asserted ctx ->
                  VerdictTotalAssuming (filterTotalityAssumptions isExternalName (terminatingAssumptions [idName dfun]))
            _ -> VerdictTotal CoreTotalityProv
          (fld_infos, fld_reasons) = unzip
            [ buildOneField idx field
            | (idx, field) <- zip [0 :: Int ..] (ldf_fields ldf)
            ]
      in LocalDFunSummary
           { lds_info          = TotalityDFunInfo own_v fld_infos
           , lds_own_reason    = Nothing
           , lds_field_reasons = fld_reasons
           }
  where
    dfun       = ldf_id ldf
    own_ids    = filter isId (ldf_bndrs ldf)
    dslots     = dictSlotsOf own_ids
    dict_env   = mkVarEnv [ (p, (i, [], cls)) | (i, p, cls) <- dslots ]
    init_um    = IntMap.fromList [ (i, DictFields []) | (i, _, _) <- dslots ]
    n_sc       = length (classSCTheta (ldf_cls ldf))
    is_bad_co  = isJust . cc_cast_reason ctx
    is_rule v  = idName v `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v

    lookup_fp v
      | is_rule v = Nothing
      | Just fp <- lookupNameEnv (cc_dict_footprints ctx) (idName v)
      , Just st <- lookupNameEnv status_env (idName v)
      , isTotalOrAssumingStatus st = Just fp
      | isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just (cc_this_mod ctx)
      , not (cc_source_import ctx (idName v))
      , let info = cc_imported_totality ctx v
      , isTotalOrAssumingInfo info
      , let fp = totalityDictFootprint info
      , not (null fp) = Just fp
      | otherwise = Nothing

    isDFunOwnFailure r = case r of
      MissingCases {}      -> True
      NonPositiveType {}   -> True
      EscapingRecursion {} -> True
      NoDecrease {}        -> True
      TooManyGraphs        -> True
      RuleHead             -> True
      UnsupportedBinding   -> True
      PluginRefuted {}     -> True
      _                    -> False

    mkFieldNode expr = NodeDef
      { nd_var   = dfun
      , nd_body  = expr
      , nd_env   = WalkEnv
          { we_self       = dfun
          , we_pats       = map SizeVar own_ids
          , we_aliases    = emptyVarEnv
          , we_dict_exprs = emptyVarEnv
          , we_known      = emptyVarEnv
          , we_ho_funs    = emptyVarEnv
          , we_ho_vals    = emptyVarEnv
          , we_subterms   = emptyVarEnv
          , we_nodes      = emptyVarEnv
          , we_checked    = True
          , we_allow_type_error = False
          , we_bound      = mkVarSet own_ids
          }
      , nd_extra       = []
      , nd_extra_assumed = emptyTotalityAssumptions
      , nd_asserted_by = Nothing
      , nd_trusted_by  = Nothing
      }

    outToStatus expr out
      | idName dfun `elemNameSet` cc_trusted ctx
      , not (idName dfun `elemNameSet` cc_declared_partial ctx)
      = (TotalAssuming (mergeTotalityAssumptions (trustedAssumptions [idName dfun]) (wo_assumed out)), Nothing)
      | not (null (wo_defs out)) = (status, statusReason status)
      | Just r <- resolveBestReason ctx (wo_bad out) = case status of
          Total _ -> (status, Nothing)
          _ ->
            let st | isUnconditionalBottomExpr False expr = NotTotal r
                   | otherwise                            = UnknownTotality r
            in (st, Just r)
      | otherwise = case nubSortNames (wo_boot out) of
          bs@(_ : _) -> (TotalPendingBoot (wo_prov out) (wo_assumed out) bs, Just (CallsSourceImport (head bs)))
          [] ->
            if isEmptyTotalityAssumptions (wo_assumed out)
              then (Total (wo_prov out), Nothing)
              else (TotalAssuming (wo_assumed out), Nothing)

    evalFieldExpr field =
      outToStatus field (walkNode ctx status_env dfun_summaries emptyNameEnv (mkFieldNode field))

    evalFieldExprUsage u expr =
      fst (outToStatus expr (walkNodeWithUsage ctx status_env dfun_summaries emptyNameEnv (Just u) (mkFieldNode expr)))

    fieldFootprint field
      | null dslots = []
      | otherwise   =
          let (um, _) = exprDictUsage is_rule lookup_fp emptyNameEnv dict_env init_um field
          in dictUsageMapToFootprint um

    buildOneField idx field =
      let (st, mb_r) = evalFieldExpr field
          ver        = verdictOf st
          fp         = fieldFootprint field
          info
            | idx < n_sc = buildSuperField ver fp field
            | otherwise  = DFunField ver fp
      in (info, mb_r)

    resolveSuperExpr :: Int -> CoreExpr -> Maybe CoreExpr
    resolveSuperExpr 0 e = Just e
    resolveSuperExpr fuel e = do
      inner <- stripSafeCasts is_bad_co e
      case collectArgs inner of
        (Var v, args)
          | Just rhs <- lookupVarEnv (cc_ev_env ctx) v ->
              resolveSuperExpr (fuel - 1) (mkApps rhs args)
          | Just lsw <- lookupNameEnv (cc_local_sc_wrappers ctx) (idName v)
          , not (is_rule v)
          , equalLength (lsw_bndrs lsw) args
          , Just body' <- substCoreAndCheckCos is_bad_co (zip (lsw_bndrs lsw) args) (lsw_cos lsw) (lsw_body lsw) ->
              resolveSuperExpr (fuel - 1) body'
        _ -> Just inner

    lookupKnownDFunInfo :: Id -> Maybe (TotalityVerdict, [DFunFieldTotality])
    lookupKnownDFunInfo v
      | is_rule v = Nothing
      | Just lds <- lookupNameEnv dfun_summaries (idName v)
      , TotalityDFunInfo sub_own sub_fs <- lds_info lds
      = Just (sub_own, sub_fs)
      | isDFunId v
      , isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just (cc_this_mod ctx)
      , not (cc_source_import ctx (idName v))
      , TotalityDFunInfo sub_own sub_fs <- cc_imported_totality ctx v
      = Just (sub_own, sub_fs)
      | otherwise = Nothing

    buildSuperField :: TotalityVerdict -> DictParamFootprint -> CoreExpr -> DFunFieldTotality
    buildSuperField whole_v whole_fp field =
      case resolveSuperExpr 8 field of
        Just resolved
          | VerdictTotal CoreTotalityProv <- whole_v
          , Just (slot, path, _) <- matchDictArg is_rule dict_env resolved
          -> DFunParamField slot path
          | (Var sub_df, sub_args) <- collectArgs (stripTicksOnly resolved)
          , Just (res_cls, _) <- getClassPredTys_maybe (exprType resolved)
          , Just (df_cls, _)  <- getClassPredTys_maybe (dfunHead (idType sub_df))
          , res_cls == df_cls
          , Just (sub_own, sub_fs) <- lookupKnownDFunInfo sub_df
          -> if whole_v == VerdictTotal CoreTotalityProv && null dslots
               then DFunField whole_v whole_fp
               else let sub_val_args = filter isValArg sub_args
                        composed = map (composeSubField 1 sub_own sub_val_args) sub_fs
                    in DFunSuperField whole_v composed whole_fp
        _ -> DFunField whole_v whole_fp

    composeSubField :: Int -> TotalityVerdict -> [CoreExpr] -> DFunFieldTotality -> DFunFieldTotality
    composeSubField _ sub_own sub_val_args (DFunParamField sub_slot sub_path) =
      case listToMaybe (drop sub_slot sub_val_args) of
        Just arg
          | sub_own == VerdictTotal CoreTotalityProv
          , Just (slot, path, _) <- matchDictArg is_rule dict_env arg
          , length path + length sub_path <= maxDictUsageDepth
          -> DFunParamField slot (path ++ sub_path)
          | otherwise ->
              let u = nestPathUsage sub_path DictWhole
                  usage_at j = if j == sub_slot then u else DictFields []
                  (v', fp') = evalSubArgs sub_own (VerdictTotal CoreTotalityProv) usage_at sub_val_args
              in DFunField v' fp'
        Nothing -> DFunField sub_own []
    composeSubField _ sub_own sub_val_args (DFunField sv sfp) =
      let (v', fp') = evalSubArgs sub_own sv (lookupDictUsage sfp) sub_val_args
      in DFunField v' fp'
    composeSubField depth sub_own sub_val_args (DFunSuperField sv sfs sfp) =
      let (v', fp') = evalSubArgs sub_own sv (lookupDictUsage sfp) sub_val_args
      in if depth >= maxDictUsageDepth - 1 || (v' == VerdictTotal CoreTotalityProv && null dslots)
           then DFunField v' fp'
           else DFunSuperField v' (map (composeSubField (depth + 1) sub_own sub_val_args) sfs) fp'

    evalSubArgs
      :: TotalityVerdict
      -> TotalityVerdict
      -> (Int -> DictUsage)
      -> [CoreExpr]
      -> (TotalityVerdict, DictParamFootprint)
    evalSubArgs sub_own sv usage_at sub_val_args =
      let (v_final, um_final) = foldl' step (combineTwoVerdicts sub_own sv, init_um) (zip [0 :: Int ..] sub_val_args)
      in (v_final, dictUsageMapToFootprint um_final)
      where
        step (v_acc, um_acc) (j, arg_j) =
          let u_j = usage_at j
          in case matchDictArg is_rule dict_env arg_j of
               Just (slot, path, _) ->
                 (v_acc, IntMap.insertWith mergeDictUsage slot (nestPathUsage path u_j) um_acc)
               Nothing ->
                 let st_j   = evalFieldExprUsage u_j arg_j
                     v_acc' = combineTwoVerdicts v_acc (verdictOf st_j)
                     fvs    = exprFreeIds arg_j
                     um_acc' = foldl' (\m (slot, p, _) ->
                                         if p `elemVarSet` fvs
                                           then IntMap.insert slot DictWhole m
                                           else m)
                                      um_acc dslots
                 in (v_acc', um_acc')

-- | Which dictionary fields a default method selects from its class dictionary
-- parameter, or 'Nothing' if the dictionary escapes.
-- See Note [Totality of class instances and methods].
defaultMethodSelections :: CoreExpr -> Maybe [Int]
defaultMethodSelections rhs = case break isNonCoVarId bndrs of
  (_, d_bndr : _)
    | Just (cls, _) <- getClassPredTys_maybe (idType d_bndr)
    -> nubSortInts <$> go cls (unitVarSet d_bndr) body
  _ -> Nothing
  where
    (_, bndrs, body) = splitNodeRhs rhs

    go cls aliases expr = case expr of
      Var x
        | x `elemVarSet` aliases -> Nothing
        | otherwise              -> Just []
      Lit _      -> Just []
      Type _     -> Just []
      Coercion _ -> Just []
      App {} ->
        let (f, args) = collectArgs expr
            val_args  = filter isValArg args
        in case (stripCasts f, val_args) of
             (Var sel, d : rest)
               | isClassOpId_maybe sel == Just cls
               , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
               , Var x <- stripCasts d
               , x `elemVarSet` aliases
               -> (sel_idx :) . concat <$> traverse (go cls aliases) rest
             _ -> (++) <$> go cls aliases f <*> (concat <$> traverse (go cls aliases) args)
      Lam b inner -> go cls (delVarSet aliases b) inner
      Let (NonRec b r) inner -> case stripCasts r of
        Var x | x `elemVarSet` aliases -> go cls (extendVarSet aliases b) inner
        _ -> (++) <$> go cls aliases r <*> go cls (delVarSet aliases b) inner
      Let (Rec prs) inner ->
        let aliases' = delVarSetList aliases (map fst prs)
        in (++) <$> (concat <$> traverse (go cls aliases' . snd) prs) <*> go cls aliases' inner
      Case scrut b _ alts ->
        let goAlt (Alt _ bs r) = go cls (delVarSetList aliases (b : bs)) r
        in (++) <$> go cls aliases scrut <*> (concat <$> traverse goAlt alts)
      Cast e _          -> go cls aliases e
      Tick _ e          -> go cls aliases e
      Pack _ _ e        -> go cls aliases e
      Unpack tv x p b   -> (++) <$> go cls aliases p <*> go cls (delVarSetList aliases [tv, x]) b

    nubSortInts = dedup . List.sort
      where
        dedup []       = []
        dedup [x]      = [x]
        dedup (x:y:xs)
          | x == y     = dedup (y:xs)
          | otherwise  = x : dedup (y:xs)

-- | Does a binding record a verdict in the module interface?
recordsVerdict :: Id -> Bool
recordsVerdict v = isExternalName (idName v)

-- | Force the verdicts, so that a failure happens inside the check.
forceVerdicts :: NameEnv TotalityInfo -> NameEnv TotalityInfo
forceVerdicts env = rnf (nonDetNameEnvElts env) `seq` env

-- | The kind of a reason, for the interface.
reasonKind :: TotalityReason -> ReasonKind
reasonKind r = case r of
  MissingCases {}        -> ReasonMissingCases
  PartialSelector {}     -> ReasonPartialSelector
  CallsBottom {}         -> ReasonCallsBottom
  DeferredTypeError      -> ReasonDeferredTypeError
  MissingRecordField     -> ReasonMissingRecordField
  NonPositiveType {}     -> ReasonNonPositiveType
  EscapingRecursion {}   -> ReasonEscapingRecursion
  NoDecrease {}          -> ReasonNoDecrease
  TooManyGraphs          -> ReasonTooManyGraphs
  RuleHead               -> ReasonRuleHead
  CallsNotTotal {}       -> ReasonCallsNotTotal
  CallsUnclassified {}   -> ReasonCallsNotTotal
  CallsImported {}       -> ReasonCallsNotTotal
  CallsSourceImport {}   -> ReasonSourceImport
  CallsUnchecked {}      -> ReasonCallsUnchecked
  CallsInstanceMethod {} -> ReasonInstance
  UsesInstance {}        -> ReasonInstance
  ForeignCall {}         -> ReasonForeignCall
  UnsafePrimOp {}        -> ReasonUnsafe
  UnsafeId {}            -> ReasonUnsafe
  UncheckedLargeElim     -> ReasonLargeElim
  UnsupportedBinding     -> ReasonUnsupported
  DeclaredPartial        -> ReasonUnsupported
  PluginRefuted {}       -> ReasonPluginRefuted

-- | The name that a recorded reason keeps.
recordedCulprit :: TotalityReason -> Maybe Name
recordedCulprit r = case r of
  NonPositiveType n -> Just n
  UsesInstance ty   -> tyConName <$> tyConAppTyCon_maybe ty
  _                 -> reasonCulprit r

-- | Record the totality verdicts on the top-level binders of a program.
-- See Note [Totality verdicts in interfaces].
setTotalityVerdicts :: NameEnv TotalityInfo -> CoreProgram -> CoreProgram
setTotalityVerdicts verdicts binds
  | isEmptyNameEnv verdicts = binds
  | otherwise = map setBind binds
  where
    setBind (NonRec b e) = NonRec (set b) e
    setBind (Rec prs)    = Rec [ (set b, e) | (b, e) <- prs ]
    set b = case lookupNameEnv verdicts (idName b) of
      Just tot -> modifyIdInfo (`setTotalityInfo` tot) b
      Nothing  -> b

-- | Copy the totality verdicts of the desugared binders into the type
-- environment of a typecheck-only interface.
-- See Note [Totality verdicts in interfaces].
copyTotalityVerdicts :: CoreProgram -> TypeEnv -> TypeEnv
copyTotalityVerdicts binds env0 = foldl' add env0 (bindersOfBinds binds)
  where
    add env b = case totalityInfo (idInfo b) of
      TotalityUnchecked -> env
      tot -> case lookupTypeEnv env (idName b) of
        Just (AnId v) -> extendTypeEnv env (AnId (modifyIdInfo (`setTotalityInfo` tot) v))
        _             -> env

-- | Order top-level bindings deterministically by source span and name.
compareTopBinding :: TopBinding -> TopBinding -> Ordering
compareTopBinding a b =
  compareSpanAndName (tbSpan a) (tbName a) (tbSpan b) (tbName b)

-- | Order source-level declarations deterministically by source span and name.
compareSpanAndName :: SrcSpan -> Name -> SrcSpan -> Name -> Ordering
compareSpanAndName sp1 nm1 sp2 nm2 =
  case compareSpan sp1 sp2 of
    EQ  -> stableNameCmp nm1 nm2
    ord -> ord
  where
    compareSpan (RealSrcSpan r1 _) (RealSrcSpan r2 _) = compare r1 r2
    compareSpan (RealSrcSpan _ _)  _                  = LT
    compareSpan _                  (RealSrcSpan _ _)  = GT
    compareSpan _                  _                  = EQ

-- | Collect the top-level bindings of this module, user-written or not,
-- including dictionary functions, instance methods, and default methods.
-- See Note [Totality of class instances and methods].
collectTopBindings :: Module -> LHsBinds GhcTc -> [TopBinding]
collectTopBindings this_mod binds = concatMap top binds
  where
    -- Instance methods ($c...) and superclass bindings ($cp...) carry internal
    -- local names (nameModule_maybe == Nothing); keep them alongside external
    -- bindings of this module.
    local nm = case nameModule_maybe nm of
      Just m  -> m == this_mod
      Nothing -> True

    mk poly loc outer = TopBinding
      { tbPolyId    = poly
      , tbName      = idName poly
      , tbSpan      = loc
      , tbOuterBind = Just outer
      , tbUser      = not (isDerivedOccName (getOccName (idName poly)))
                        && not (isGeneratedSrcSpan (nameSrcSpan (idName poly)))
                        && not (isGeneratedSrcSpan loc)
      }

    top lbind@(L loc bind) = case bind of
      XHsBindsLR abs_b@(AbsBinds { abs_exports = exports, abs_binds = inner_binds }) ->
        let mono_to_abe = mkNameEnv
              [ (idName (abe_mono abe), abe)
              | abe <- exports
              , local (idName (abe_poly abe))
              ]
            from_inner = concatMap (innerTop lbind loc abs_b mono_to_abe) inner_binds
            covered    = mkNameSet (map tbName from_inner)
            -- Dictionary functions, superclass bindings, and VarBind-backed
            -- exports do not wrap a FunBind/PatBind directly.
            from_exports =
              [ mk (abe_poly abe) (locA loc)
                   (L loc (XHsBindsLR (abs_b { abs_exports = [abe] })))
              | abe <- exports
              , local (idName (abe_poly abe))
              , not (idName (abe_poly abe) `elemNameSet` covered)
              ]
        in from_inner ++ from_exports
      VarBind { var_id = poly }
        | local (idName poly) -> [mk poly (locA loc) lbind]
      FunBind { fun_id = L _ poly }
        | local (idName poly) -> [mk poly (locA loc) lbind]
      PatBind { pat_lhs = lhs } ->
        [ mk bndr (locA loc) lbind
        | bndr <- collectPatBinders CollNoDictBinders lhs
        , local (idName bndr)
        ]
      _ -> []

    -- Each export of an AbsBinds is desugared alone, so that the other
    -- members become local nodes. See Note [Totality of desugared Core].
    innerTop outer_lbind outer_loc abs_b mono_to_abe (L inner_loc inner) = case inner of
      FunBind { fun_id = L _ mono }
        | Just abe <- lookupNameEnv mono_to_abe (idName mono) ->
            [ mk (abe_poly abe) (locA inner_loc)
                 (L outer_loc (XHsBindsLR (abs_b { abs_exports = [abe] }))) ]
      PatBind { pat_lhs = lhs } ->
        [ mk poly (locA inner_loc) outer_lbind
        | bndr <- collectPatBinders CollNoDictBinders lhs
        , Just (ABE { abe_poly = poly }) <- [lookupNameEnv mono_to_abe (idName bndr)]
        ]
      _ -> []

-- | The top-level bindings of this module that a binding's Core refers to.
bindingCallees :: NameSet -> BindingCore -> [Name]
bindingCallees top_set bc =
  [ nm
  | (_, rhs) <- bc_pairs bc
  , v <- exprSomeFreeVarsList isId rhs
  , let nm = idName v
  , nm `elemNameSet` top_set
  ]

-- | Enable pattern-match exhaustiveness checks in a local 'DynFlags' copy.
-- Disable rewrite rules so list literals desugar to constructors rather than
-- @build@ at @-O1@/@-O2@, and unset overlap and redundant-bang warnings that
-- totality checking ignores. See Note [Advisory totality report].
enablePmcFlags :: DynFlags -> DynFlags
enablePmcFlags dflags =
  foldl' wopt_set
    (foldl' wopt_unset (gopt_unset (gopt_unset dflags Opt_Hpc) Opt_EnableRewriteRules)
       [ Opt_WarnOverlappingPatterns
       , Opt_WarnRedundantBangPatterns ])
    [ Opt_WarnIncompletePatterns
    , Opt_WarnIncompleteUniPatterns
    , Opt_WarnIncompleteRecordSelectors
    , Opt_WarnIncompletePatternsRecUpd ]

-- | Prepare a fast lookup from 'TopBinding' to a reused 'BindingCore' from
-- the module's shared desugaring pass, returning 'Nothing' for any binding
-- that must fall back to private 'desugarBinding'.
-- See Note [Sharing desugaring with totality checking].
prepareSharedDesugar
  :: DynFlags
  -> DynFlags
  -> SimpleOpts
  -> NameSet
  -> Bool
  -> NameSet
  -> SharedDesugar
  -> TopBinding
  -> Maybe BindingCore
prepareSharedDesugar dflags pmc_dflags opts top_set has_local_complete complete_names sd =
  \tb -> case tbOuterBind tb of
    Nothing -> Nothing
    Just outer
      | not shared_usable -> Nothing
      | otherwise -> case lookupNameEnv sd_pair_env (tbName tb) of
          Just (b, rhs)
            | all (\v -> not (idName v `elemNameSet` sd_extra_set))
                  (exprSomeFreeVarsList isId rhs)
            , let scan = scanBindForTotality True pmc_dflags complete_names outer
            , not (rewrite_rules && bs_list_rewrite scan)
            , not (bs_uses_complete scan) ->
                Just BindingCore
                  { bc_coverage = Nothing
                  , bc_checked  = not (bs_has_pat_error scan) && bs_all_checked scan
                  , bc_pairs    = [(b, totalitySimpleOpt opts rhs)]
                  }
          _ -> Nothing
  where
    rewrite_rules = gopt Opt_EnableRewriteRules dflags
    all_ms        = bagToList (getMessages (sd_msgs sd))
    has_err       = any isIntrinsicErrorMessage all_ms
    has_inc       = sd_skip_pmc_incomplete sd
                    || any (isJust . incompleteReason . errMsgDiagnostic) all_ms
    -- Disable shared desugar whenever any incomplete-pattern diagnostic exists
    -- in the module (avoiding LINE-pragma span redirection) or whenever the
    -- module defines a local COMPLETE pragma.
    shared_usable =
      not has_err
      && not has_inc
      && not has_local_complete
      && not (gopt Opt_Hpc dflags)
    sd_pair_env   = mkNameEnv [ (idName b, (b, rhs)) | (b, rhs) <- sd_binds sd ]
    sd_extra_set  = mkNameSet
      [ idName b
      | (b, _) <- sd_binds sd
      , not (idName b `elemNameSet` top_set)
      ]

-- | Collect all constructor and result TyCon names referenced by @COMPLETE@
-- pragmas in scope.
completeMatchNames :: CompleteMatches -> NameSet
completeMatchNames cms = mkNameSet $ concat
  [ uniqDSetToList (cmConLikes cm) ++ maybeToList (cmResultTyCon cm)
  | cm <- cms
  ]

-- | Summary of a single direct traversal over a typechecked binding, replacing
-- separate generic SYB walks for list-literal rewrite detection, @COMPLETE@
-- pragma sensitivity, explicit @patError@ calls, and match coverage status.
-- See Note [Sharing desugaring with totality checking].
data BindScan = BindScan
  { bs_list_rewrite  :: !Bool
  , bs_uses_complete :: !Bool
  , bs_has_pat_error :: !Bool
  , bs_all_checked   :: !Bool
  }

-- | Scan a typechecked binding in one direct structural pass without entering
-- types, wrappers, annotations, or evidence bindings.
scanBindForTotality :: Bool -> DynFlags -> NameSet -> LHsBind GhcTc -> BindScan
scanBindForTotality skip_pmc_checked dflags complete_names =
  goLBind (BindScan False False False True)
  where
    goLBind :: BindScan -> LHsBind GhcTc -> BindScan
    goLBind !acc (L _ bind) = goBind acc bind

    goBind :: BindScan -> HsBind GhcTc -> BindScan
    goBind !acc bind = case bind of
      FunBind { fun_matches = mg } -> goMG goLExpr acc mg
      PatBind { pat_lhs = lhs, pat_rhs = grhss } ->
        goGRHSs goLExpr (goLPat acc lhs) grhss
      VarBind { var_rhs = rhs } -> goLExpr acc rhs
      PatSynBind {} -> acc
      XHsBindsLR (AbsBinds { abs_binds = bs }) -> foldl' goLBind acc bs

    goLocalBinds :: BindScan -> LHsLocalBinds GhcTc -> BindScan
    goLocalBinds !acc (L _ lb) = case lb of
      EmptyLocalBinds {} -> acc
      HsValBinds _ vb -> case vb of
        XValBindsLR (HsVBG grps _) ->
          foldl' (\a (_, bs) -> foldl' goLBind a bs) acc grps
        ValBinds _ vbs ->
          foldl' (\a v -> case v of VbBind b -> goLBind a b; VbSig {} -> a) acc vbs
      HsIPBinds _ (IPBinds _ ip_binds) ->
        foldl' (\a (L _ (IPBind _ _ rhs)) -> goLExpr a rhs) acc ip_binds

    goMG :: (BindScan -> body -> BindScan) -> BindScan -> MatchGroup GhcTc body -> BindScan
    goMG goBody !acc (MG { mg_ext = MatchGroupTc { mg_origin = origin }, mg_alts = L _ alts }) =
      let ok = bs_all_checked acc && originChecked origin && all (exhaustive dflags . m_ctxt . unLoc) alts
          acc1 = acc { bs_all_checked = ok }
      in foldl' (goMatch goBody) acc1 alts

    originChecked (Generated _ SkipPmc) = skip_pmc_checked
    originChecked origin                = requiresPMC origin

    goMatch :: (BindScan -> body -> BindScan) -> BindScan -> LMatch GhcTc body -> BindScan
    goMatch goBody !acc (L _ (Match { m_pats = L _ pats, m_grhss = grhss })) =
      goGRHSs goBody (foldl' goLPat acc pats) grhss

    goGRHSs :: (BindScan -> body -> BindScan) -> BindScan -> GRHSs GhcTc body -> BindScan
    goGRHSs goBody !acc (GRHSs _ grhss local_binds) =
      let acc1 = foldl' (goGRHS goBody) acc grhss
      in goLocalBinds acc1 local_binds

    goGRHS :: (BindScan -> body -> BindScan) -> BindScan -> LGRHS GhcTc body -> BindScan
    goGRHS goBody !acc (L _ (GRHS _ guards body)) =
      goBody (foldl' (goLStmt goLExpr) acc guards) body

    goLStmt :: (BindScan -> body -> BindScan) -> BindScan -> LStmt GhcTc body -> BindScan
    goLStmt goBody !acc (L _ stmt) = case stmt of
      LastStmt _ body _ ret ->
        goSyntaxExpr (goBody acc body) ret
      BindStmt (XBindStmtTc { xbstc_bindOp = bind_op, xbstc_failOp = fail_op }) pat body ->
        let acc1 = acc { bs_all_checked = bs_all_checked acc && isSimpleIrrefutablePat (unLoc pat) }
            acc2 = goBody (goLPat acc1 pat) body
            acc3 = goSyntaxExpr acc2 bind_op
        in maybe acc3 (goSyntaxExpr acc3) fail_op
      BodyStmt _ body seq_op guard_op ->
        goSyntaxExpr (goSyntaxExpr (goBody acc body) seq_op) guard_op
      LetStmt _ binds -> goLocalBinds acc binds
      ParStmt _ blocks mzip_op bind_op ->
        let acc1 = foldl' (\a (ParStmtBlock _ stmts _ ret_op) ->
                             goSyntaxExpr (foldl' (goLStmt goLExpr) a stmts) ret_op)
                          acc (toList blocks)
        in goSyntaxExpr (goExpr acc1 mzip_op) bind_op
      TransStmt { trS_stmts = stmts, trS_using = using, trS_by = mb_by
                , trS_ret = ret, trS_bind = bind, trS_fmap = fmap_e } ->
        let acc1 = foldl' (goLStmt goLExpr) acc stmts
            acc2 = goLExpr acc1 using
            acc3 = maybe acc2 (goLExpr acc2) mb_by
        in goExpr (goSyntaxExpr (goSyntaxExpr acc3 ret) bind) fmap_e
      RecStmt { recS_stmts = L _ stmts
              , recS_ret_fn = ret, recS_mfix_fn = mfix, recS_bind_fn = bind
              , recS_ext = RecStmtTc { recS_later_rets = lrs, recS_rec_rets = rrs } } ->
        let acc1 = foldl' (goLStmt goBody) acc stmts
            acc2 = foldl' goExpr (foldl' goExpr acc1 lrs) rrs
        in goSyntaxExpr (goSyntaxExpr (goSyntaxExpr acc2 ret) mfix) bind
      XStmtLR (ApplicativeStmt _ args mb_join) ->
        let acc1 = foldl' goAppArg acc args
        in maybe acc1 (goSyntaxExpr acc1) mb_join
      where
        goAppArg !a (op, arg) =
          let a1 = goSyntaxExpr a op
          in case arg of
               ApplicativeArgOne { xarg_app_arg_one = mb_fail, app_arg_pattern = pat, arg_expr = rhs } ->
                 let a2 = a1 { bs_all_checked = bs_all_checked a1 && isSimpleIrrefutablePat (unLoc pat) }
                     a3 = goLExpr (goLPat a2 pat) rhs
                 in maybe a3 (goSyntaxExpr a3) mb_fail
               ApplicativeArgMany { app_stmts = stmts, final_expr = fe, bv_pattern = pat } ->
                 goLPat (goExpr (foldl' (goLStmt goLExpr) a1 stmts) fe) pat

    goSyntaxExpr :: BindScan -> SyntaxExpr GhcTc -> BindScan
    goSyntaxExpr !acc (SyntaxExprTc { syn_expr = e }) = goExpr acc e
    goSyntaxExpr !acc NoSyntaxExprTc                  = acc

    goOverLit :: BindScan -> HsOverLit GhcTc -> BindScan
    goOverLit !acc (OverLit { ol_ext = OverLitTc { ol_witness = e } }) = goExpr acc e

    goLExpr :: BindScan -> LHsExpr GhcTc -> BindScan
    goLExpr !acc (L _ e) = goExpr acc e

    goExpr :: BindScan -> HsExpr GhcTc -> BindScan
    goExpr !acc expr = case expr of
      HsVar _ (L _ v)
        | v `hasKey` patErrorIdKey -> acc { bs_has_pat_error = True }
        | otherwise                -> acc
      HsOverLit _ ol               -> goOverLit acc ol
      HsLit {}                     -> acc
      HsQualLit {}                 -> acc
      HsLam _ _ mg                 -> goMG goLExpr acc mg
      HsApp _ e1 e2                -> goLExpr (goLExpr acc e1) e2
      HsAppType _ e _              -> goLExpr acc e
      NegApp _ e neg_op            -> goSyntaxExpr (goLExpr acc e) neg_op
      HsPar _ e                    -> goLExpr acc e
      ExplicitTuple _ args _       ->
        foldl' (\a arg -> case arg of Present _ e -> goLExpr a e; Missing {} -> a) acc args
      ExplicitSum _ _ _ e          -> goLExpr acc e
      HsCase _ scrut mg            -> goMG goLExpr (goLExpr acc scrut) mg
      HsIf _ p t e                 -> goLExpr (goLExpr (goLExpr acc p) t) e
      HsMultiIf _ grhss            -> foldl' (goGRHS goLExpr) acc (toList grhss)
      HsLet _ binds body           -> goLExpr (goLocalBinds acc binds) body
      HsDo _ flavour (L _ stmts) ->
        let acc1 = case flavour of
              ListComp -> acc { bs_list_rewrite = True }
              _        -> acc
        in foldl' (goLStmt goLExpr) acc1 stmts
      ExplicitList _ es ->
        foldl' goLExpr (acc { bs_list_rewrite = True }) es
      RecordCon { rcon_ext = con_e, rcon_flds = flds } ->
        foldl' (\a (L _ fld) -> goLExpr a (hfbRHS fld)) (goExpr acc con_e) (rec_flds flds)
      ExprWithTySig _ e _          -> goLExpr acc e
      ArithSeq _ mb_from info ->
        let acc1 = maybe acc (goSyntaxExpr acc) mb_from
        in case info of
             From e1             -> goLExpr acc1 e1
             FromThen e1 e2      -> goLExpr (goLExpr acc1 e1) e2
             FromTo e1 e2        -> goLExpr (goLExpr acc1 e1) e2
             FromThenTo e1 e2 e3 -> goLExpr (goLExpr (goLExpr acc1 e1) e2) e3
      HsTypedBracket _ e           -> goLExpr acc e
      HsUntypedBracket {}          -> acc
      HsTypedSplice {}             -> acc
      HsProc _ pat cmd_top         -> goLCmdTop (goLPat acc pat) cmd_top
      HsStatic _ e                 -> goLExpr acc e
      HsPragE _ _ e                -> goLExpr acc e
      HsHole {}                    -> acc
      XExpr xe -> case xe of
        WrapExpr _ e                           -> goExpr acc e
        ExpandedThingTc (HSE _ e)              -> goLExpr acc e
        RetainedAppTc _ _ f a                  -> goLExpr (goLExpr acc f) a
        NativeExistsPack _ _ p                 -> goLExpr acc p
        NativeExistsUnpack _ _ _ p b           -> goLExpr (goLExpr acc p) b
        NativeExistsQualUnpack _ _ _ _ p b     -> goLExpr (goLExpr acc p) b
        NativeCaseAlias s _ _ _ b              -> goLExpr (goLExpr acc s) b
        NativeLetAlias r _ _ _ _ b             -> goLExpr (goLExpr acc r) b
        ConLikeTc {}                           -> acc
        HsTick _ e                             -> goLExpr acc e
        HsBinTick _ _ e                        -> goLExpr acc e
        HsRecSelTc {}                          -> acc
      HsOverLabel x _              -> dataConCantHappen x
      HsIPVar x _                  -> dataConCantHappen x
      OpApp x _ _ _                -> dataConCantHappen x
      SectionL x _ _               -> dataConCantHappen x
      SectionR x _ _               -> dataConCantHappen x
      RecordUpd x _ _              -> dataConCantHappen x
      HsGetField x _ _             -> dataConCantHappen x
      HsProjection x _             -> dataConCantHappen x
      HsUntypedSplice x _          -> dataConCantHappen x
      HsEmbTy x _                  -> dataConCantHappen x
      HsStar x                     -> dataConCantHappen x
      HsForAll x _ _               -> dataConCantHappen x
      HsQual x _ _                 -> dataConCantHappen x
      HsFunArr x _ _ _             -> dataConCantHappen x

    goLCmdTop :: BindScan -> LHsCmdTop GhcTc -> BindScan
    goLCmdTop !acc (L _ (HsCmdTop _ cmd)) = goLCmd acc cmd

    goLCmd :: BindScan -> LHsCmd GhcTc -> BindScan
    goLCmd !acc (L _ cmd) = goCmd acc cmd

    goCmd :: BindScan -> HsCmd GhcTc -> BindScan
    goCmd !acc cmd = case cmd of
      HsCmdArrApp _ e1 e2 _ _  -> goLExpr (goLExpr acc e1) e2
      HsCmdArrForm _ op _ cmds -> foldl' goLCmdTop (goLExpr acc op) cmds
      HsCmdApp _ c e           -> goLExpr (goLCmd acc c) e
      HsCmdLam _ _ mg          -> goMG goLCmd acc mg
      HsCmdPar _ c             -> goLCmd acc c
      HsCmdCase _ scrut mg     -> goMG goLCmd (goLExpr acc scrut) mg
      HsCmdIf _ cond_op p t e  -> goLCmd (goLCmd (goLExpr (goSyntaxExpr acc cond_op) p) t) e
      HsCmdLet _ binds c       -> goLCmd (goLocalBinds acc binds) c
      HsCmdDo _ (L _ stmts)    -> foldl' (goLStmt goLCmd) acc stmts
      XCmd (HsWrap _ c)        -> goCmd acc c

    goLPat :: BindScan -> LPat GhcTc -> BindScan
    goLPat !acc (L _ p) = goPat acc p

    goPat :: BindScan -> Pat GhcTc -> BindScan
    goPat !acc pat =
      let acc1 = if bs_uses_complete acc
                   then acc
                   else acc { bs_uses_complete = patUsesComplete pat }
      in case pat of
        WildPat {}                  -> acc1
        VarPat {}                   -> acc1
        LitPat {}                   -> acc1
        QualLitPat {}               -> acc1
        SplicePat {}                -> acc1
        InvisPat {}                 -> acc1
        EmbTyPat {}                 -> acc1
        LazyPat _ p                 -> goLPat acc1 p
        AsPat _ _ p                 -> goLPat acc1 p
        ParPat _ p                  -> goLPat acc1 p
        BangPat _ p                 -> goLPat acc1 p
        SumPat _ p _ _              -> goLPat acc1 p
        SigPat _ p _                -> goLPat acc1 p
        ModifiedPat _ _ p           -> goLPat acc1 p
        ListPat _ ps                -> foldl' goLPat acc1 ps
        TuplePat _ ps _             -> foldl' goLPat acc1 ps
        OrPat _ ps                  -> foldl' goLPat acc1 (toList ps)
        ConPat { pat_args = args }  -> foldl' goLPat acc1 (hsConPatArgs args)
        ViewPat _ e p               -> goLPat (goLExpr acc1 e) p
        NPat _ (L _ ol) mb_neg eq_op ->
          let a1 = goOverLit acc1 ol
              a2 = maybe a1 (goSyntaxExpr a1) mb_neg
          in goSyntaxExpr a2 eq_op
        NPlusKPat _ _ (L _ ol1) ol2 ge_op minus_op ->
          goSyntaxExpr (goSyntaxExpr (goOverLit (goOverLit acc1 ol1) ol2) ge_op) minus_op
        XPat (CoPat _ p _)          -> goPat acc1 p
        XPat (ExpansionPat _ p)     -> goPat acc1 p
        XPat (NativeExistsPat _ _ _ _ p) -> goPat acc1 p

    patUsesComplete :: Pat GhcTc -> Bool
    patUsesComplete pat = case pat of
      ConPat { pat_con = L _ con } -> conUsesComplete con
      ListPat {} ->
        listTyConName `elemNameSet` complete_names
          || nilDataConName `elemNameSet` complete_names
          || consDataConName `elemNameSet` complete_names
      TuplePat _ pats boxity ->
        let arity = length pats
        in tyConName (tupleTyCon boxity arity) `elemNameSet` complete_names
             || dataConName (tupleDataCon boxity arity) `elemNameSet` complete_names
      SumPat {}    -> True
      NPat {}      -> True
      NPlusKPat {} -> True
      LitPat {}    -> True
      ViewPat {}   -> True
      SplicePat {} -> True
      _            -> False

    conUsesComplete (PatSynCon {})   = True
    conUsesComplete (RealDataCon dc) =
      dataConName dc `elemNameSet` complete_names
        || tyConName (dataConTyCon dc) `elemNameSet` complete_names

    -- Reject refutable patterns in do/ApplicativeDo bind statements so that
    -- monadic pattern failure (patError) is never suppressed by we_checked.
    -- Single-constructor algebraic data constructors and tuples whose
    -- subpatterns are irrefutable cannot fail.
    isSimpleIrrefutablePat :: Pat GhcTc -> Bool
    isSimpleIrrefutablePat pat = case pat of
      WildPat {}                       -> True
      VarPat {}                        -> True
      LazyPat {}                       -> True
      ParPat _ p                       -> isSimpleIrrefutablePat (unLoc p)
      BangPat _ p                      -> isSimpleIrrefutablePat (unLoc p)
      AsPat _ _ p                      -> isSimpleIrrefutablePat (unLoc p)
      SigPat _ p _                     -> isSimpleIrrefutablePat (unLoc p)
      ModifiedPat _ _ p                -> isSimpleIrrefutablePat (unLoc p)
      TuplePat _ ps _                  -> all (isSimpleIrrefutablePat . unLoc) ps
      ConPat { pat_con = L _ (RealDataCon dc), pat_args = details }
        | Just dc' <- tyConSingleDataCon_maybe (dataConTyCon dc)
        , dc' == dc -> all (isSimpleIrrefutablePat . unLoc) (hsConPatArgs details)
      XPat (CoPat _ p _)               -> isSimpleIrrefutablePat p
      XPat (ExpansionPat _ p)          -> isSimpleIrrefutablePat p
      XPat (NativeExistsPat _ _ _ _ p) -> isSimpleIrrefutablePat p
      _                                -> False

-- | Simplify non-dependent Core with the simple optimiser while preserving
-- native dependent and existential expressions unchanged.
totalitySimpleOpt :: SimpleOpts -> CoreExpr -> CoreExpr
totalitySimpleOpt opts e
  | hasExistentialExpr e || hasNativeDependentExpr e = e
  | otherwise                                        = simpleOptExpr (opts { so_eta_red = False }) e

-- | Desugar one binding privately: run the coverage check without COMPLETE
-- pragmas and keep the Core. See Note [Advisory totality report] and
-- Note [Coverage checking of generated dependent matches].
desugarBinding :: HscEnv -> TcGblEnv -> TopBinding -> IO BindingCore
desugarBinding pmc_hsc_env tcg_env tb = case tbOuterBind tb of
  Nothing ->
    pure BindingCore { bc_coverage = Just UnsupportedBinding, bc_checked = False, bc_pairs = [] }
  Just raw_outer -> do
    let outer = enableDepMatchPmc raw_outer
    (msgs, mb_res) <- initDs pmc_hsc_env tcg_env $
      updGblEnv (\env -> env { ds_complete_matches = []
                             , ds_assume_total_args = True })
        (dsTopLHsBinds [outer])
    let dflags   = hsc_dflags pmc_hsc_env
        opts     = initSimpleOpts dflags
        all_ms   = bagToList (getMessages msgs)
        has_err  = any isIntrinsicErrorMessage all_ms
        coverage = listToMaybe (mapMaybe (incompleteReason . errMsgDiagnostic) all_ms)
    pure $ case mb_res of
      Just core | not has_err ->
        let scan = scanBindForTotality False dflags emptyNameSet outer
        in BindingCore
          { bc_coverage = coverage
          , bc_checked  = isNothing coverage && not (bs_has_pat_error scan) && bs_all_checked scan
          , bc_pairs    = [ (b, totalitySimpleOpt opts e) | (b, e) <- fromOL core ]
          }
      _ -> BindingCore { bc_coverage = Just UnsupportedBinding, bc_checked = False, bc_pairs = [] }

-- | Desugar the module's top-level evidence bindings privately.
-- See Note [Totality of class instances and methods].
desugarEvBinds :: HscEnv -> TcGblEnv -> IO [(Id, CoreExpr)]
desugarEvBinds pmc_hsc_env tcg_env = do
  (_, mb_res) <- initDs pmc_hsc_env tcg_env $
    dsEvBinds (tcg_ev_binds tcg_env) pure
  let opts = initSimpleOpts (hsc_dflags pmc_hsc_env)
  pure $ case mb_res of
    Just binds -> [ (b, totalitySimpleOpt opts e) | (b, e) <- flattenBinds binds ]
    Nothing    -> []

{- Note [Totality of class instances and methods]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Type-class dictionaries, dictionary functions ($f...), instance methods
($c...), superclass bindings ($cp...), default methods ($dm...), and
top-level evidence bindings ($d...) are checked alongside user bindings, while
remaining hidden from user-facing reports ('tbUser = False').

1. Relative totality for class selectors.
   A class method or superclass selector (other than 'WithDict') is a total
   projection on its dictionary argument. Checking a call @op @tys d args@
   therefore reduces to checking @d@ and @args@. An unapplied selector (for
   example after eta-reduction) is total relative to its dictionary argument.

2. De-virtualizing local instances and local default methods.
   A recursive or mutually recursive instance method calls itself through a
   class selector applied to its own dictionary function, for example
   @sz @Nat $dSize n@ where @$dSize = $fSizeNat@. Without de-virtualization,
   @$csz@ and @$fSizeNat@ form a spurious cycle and size-change cannot see
   the direct recursive call.
   'resolveLocalDictOps' performs bounded-fuel specialization before SCC
   analysis:
     * @op @tys d rest@ where @d@ expands through acyclic top-level evidence
       bindings, local dictionary bindings, and superclass selectors to a
       local dictionary function @$f@ reduces to the selected field of @$f@
       with @$f@'s binders substituted.
     * @$dm @tys d rest@ where @$dm@ is a local default method and @d@
       expands to a local dictionary function substitutes @$dm@'s dictionary
       binder and simplifies, which accepts non-circular defaults (such as
       superclass defaults) and exposes circular default cycles (such as an
       @Eq@ instance that defaults both @(==)@ and @(/=)@) as non-decreasing
       recursion.
     * Dead dictionary-typed @let@ bindings are dropped, and remaining
       dictionary @let@ bindings float inside outer lambdas so 'splitNodeRhs'
       exposes all method parameters to the size-change checker.

   Only acyclic dictionary bindings enter 'ev_env' ('acyclicDictEnv'). Cyclic
   top-level evidence bindings (for example from UndecidableInstances) stay in
   the SCC graph and fail totality checking.

3. Interface verdicts for dictionary functions and default methods.
   Under -fwrite-totality:
     * A dictionary function records 'TotalityDFunInfo' with its own verdict
       and per-field summaries (superclasses, then methods). Direct method
       selection @op ($f ...)@ and calls to verified functions with a
       'DictParamFootprint' check only the projected fields and their
       transitive context-dictionary requirements, while an escaping dictionary
       checks every field of the dictionary.
       See Note [Per-method dictionary totality footprints].
     * A default method records 'TotalityDefault' with its own verdict and
       the indices of the fields it selects from its dictionary parameter (or
       'Nothing' if the dictionary escapes). When an instance in another
       module applies an imported default method to its own dictionary
       function, the walk checks the default method's verdict and walks only
       the selected fields of the local dictionary function, rejecting
       cross-module circular defaults while accepting acyclic ones.
     * An imported dictionary function with 'TotalityUnchecked' (for example
       from a package built without -fwrite-totality) is rejected as
       'UsesInstance'.
-}

-- | Structural view of a local dictionary function binding.
-- See Note [Totality of class instances and methods].
data LocalDFun = LocalDFun
  { ldf_id     :: !Id
  , ldf_cls    :: !Class
  , ldf_bndrs  :: ![Var]
  , ldf_fields :: ![CoreExpr]
  , ldf_cos    :: ![Coercion]
  }

-- | Structural view of a local default method binding.
-- See Note [Totality of class instances and methods].
data LocalDefault = LocalDefault
  { ldm_bndrs :: ![Var]
  , ldm_body  :: !CoreExpr
  , ldm_cos   :: ![Coercion]
  }

-- | Data constructor of a constructor worker or wrapper identifier.
dataConOf :: Id -> Maybe DataCon
dataConOf v = case isDataConWorkId_maybe v of
  Just dc -> Just dc
  Nothing -> isDataConWrapId_maybe v

-- | Strip outer casts and ticks from a Core expression.
stripCasts :: CoreExpr -> CoreExpr
stripCasts e = case e of
  Cast inner _ -> stripCasts inner
  Tick _ inner -> stripCasts inner
  _            -> e

-- | Peel outer casts and ticks from a Core expression, returning the
-- accumulated coercions together with the inner expression.
peelCasts :: CoreExpr -> ([Coercion], CoreExpr)
peelCasts e = case e of
  Cast inner co -> let (cos, h) = peelCasts inner in (co : cos, h)
  Tick _ inner  -> peelCasts inner
  _             -> ([], e)

-- | Strip outer casts and ticks only when every stripped coercion is safe
-- (does not touch a non-positive datatype).
stripSafeCasts :: (Coercion -> Bool) -> CoreExpr -> Maybe CoreExpr
stripSafeCasts is_bad_co e =
  let (cos, inner) = peelCasts e
  in if any is_bad_co cos then Nothing else Just inner

-- | Extract the class, binders, field expressions, and outer coercions of a
-- local dictionary function. Handles both data-constructor dictionaries and
-- newtype single-field dictionaries, refusing any dictionary whose outer
-- coercions touch a non-positive datatype.
extractLocalDFun :: (Coercion -> Bool) -> Id -> CoreExpr -> Maybe LocalDFun
extractLocalDFun is_bad_co dfun rhs
  | isDFunId dfun
  , Just (cls, _) <- getClassPredTys_maybe (dfunHead (idType dfun))
  , let (rhs_cos, bndrs, body) = splitNodeRhs rhs
  , not (any is_bad_co rhs_cos)
  = let sels = classAllSelIds cls
        tc   = classTyCon cls
        mb_fields_cos = case tyConSingleDataCon_maybe tc of
          Just dc
            | let (body_cos, inner) = peelCasts body
            , not (any is_bad_co body_cos)
            , (Var con, args) <- collectArgs inner
            , dataConOf con == Just dc
            , let val_args = filter isValArg args
            , equalLength val_args sels
            -> Just (val_args, rhs_cos ++ body_cos)
          _ | isNewTyCon tc
            , [_] <- sels
            -> Just ([body], rhs_cos)
            | otherwise -> Nothing
    in fmap (\(fs, cos) -> LocalDFun dfun cls bndrs fs cos) mb_fields_cos
  | otherwise = Nothing

-- | Extract the type binders, class dictionary binder, body, and outer
-- coercions of a local default method, refusing any default method whose
-- outer coercions touch a non-positive datatype.
extractLocalDefault :: (Coercion -> Bool) -> Id -> CoreExpr -> Maybe LocalDefault
extractLocalDefault is_bad_co dm rhs
  | isDefaultMethodOcc (getOccName (idName dm))
  , let (rhs_cos, bndrs, body) = splitNodeRhs rhs
  , not (any is_bad_co rhs_cos)
  , (ty_bndrs, d_bndr : rest_bndrs) <- break isNonCoVarId bndrs
  , isJust (getClassPredTys_maybe (idType d_bndr))
  = Just (LocalDefault (ty_bndrs ++ [d_bndr]) (mkLams rest_bndrs body) rhs_cos)
  | otherwise = Nothing

-- | Keep only acyclic top-level dictionary bindings for dictionary expansion.
-- Cyclic evidence bindings remain cyclic in the main SCC graph so they fail.
acyclicDictEnv :: [(Id, CoreExpr)] -> VarEnv CoreExpr
acyclicDictEnv pairs = mkVarEnv
  [ p
  | AcyclicSCC p <- sccs
  ]
  where
    ev_set = mkNameSet (map (idName . fst) pairs)
    nodes  =
      [ DigraphNode p (idName b)
          [ idName v | v <- exprSomeFreeVarsList isId rhs, idName v `elemNameSet` ev_set ]
      | p@(b, rhs) <- pairs
      ]
    sccs = stronglyConnCompFromEdgedVerticesUniq nodes

-- | Capture-safe Core substitution for a list of binder/argument pairs, also
-- verifying that every substituted outer coercion stays free of non-positive
-- datatypes. Returns 'Nothing' if any pair has a mismatched kind or any
-- substituted coercion is unsafe.
substCoreAndCheckCos
  :: (Coercion -> Bool) -> [(Var, CoreArg)] -> [Coercion] -> CoreExpr -> Maybe CoreExpr
substCoreAndCheckCos is_bad_co pairs cos body
  | null pairs = if any is_bad_co cos then Nothing else Just body
  | all validPair pairs =
      let in_scope = mkInScopeSet (exprFreeVars body `unionVarSet` exprsFreeVars (map snd pairs))
          subst    = extendSubstList (mkEmptySubst in_scope) pairs
      in if any (is_bad_co . substCo subst) cos
           then Nothing
           else Just (substExprSC subst body)
  | otherwise = Nothing
  where
    validPair (v, Type _)     = isTyVar v
    validPair (v, Coercion _) = isCoVar v
    validPair (v, _)          = isNonCoVarId v

-- | Wrap unused dictionary or context value arguments in a default-alt 'Case'
-- so the totality walk still checks them after local dictionary reduction.
keepUnusedArgs :: [CoreExpr] -> CoreExpr -> CoreExpr
keepUnusedArgs [] body = body
keepUnusedArgs (a : as) body =
  let body' = keepUnusedArgs as body
      wild  = mkWildValBinder ManyTy (exprType a)
  in Case a wild (exprType body') [Alt DEFAULT [] body']

-- | Match a resolved dictionary expression against a local dictionary function
-- (optionally requiring a specific class) without stripping unsafe casts.
matchLocalDFun
  :: (Coercion -> Bool) -> NameEnv LocalDFun -> Maybe Class -> CoreExpr
  -> Maybe (LocalDFun, [CoreArg])
matchLocalDFun is_bad_co local_dfuns mb_cls expr = do
  inner <- stripSafeCasts is_bad_co expr
  case collectArgs inner of
    (Var df, args)
      | Just ldf <- lookupNameEnv local_dfuns (idName df)
      , maybe True (== ldf_cls ldf) mb_cls
      -> Just (ldf, args)
    _ -> Nothing

-- | Expand a dictionary expression through local and top-level dictionary
-- bindings and superclass selections to reach a local dictionary function,
-- collecting any unused value arguments dropped by superclass selections.
resolveLocalDictExpr
  :: Int
  -> (Coercion -> Bool)
  -> (Id -> Bool)
  -> VarEnv CoreExpr
  -> NameEnv LocalDFun
  -> CoreExpr
  -> Maybe (CoreExpr, [CoreExpr])
resolveLocalDictExpr 0 _ _ _ _ _ = Nothing
resolveLocalDictExpr fuel is_bad_co is_rule_head denv local_dfuns expr = do
  inner <- stripSafeCasts is_bad_co expr
  case collectArgs inner of
    (Var df, args)
      | isJust (lookupNameEnv local_dfuns (idName df))
      , not (is_rule_head df)
      -> Just (mkApps (Var df) args, [])
    (Var sel, args)
      | Just cls <- isClassOpId_maybe sel
      , classKey cls /= withDictClassKey
      , not (is_rule_head sel)
      , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
      , [inner_d] <- filter isValArg args
      , Just (inner_res, inner_dropped) <-
          resolveLocalDictExpr (fuel - 1) is_bad_co is_rule_head denv local_dfuns inner_d
      , Just (ldf, dfun_args) <- matchLocalDFun is_bad_co local_dfuns (Just cls) inner_res
      , equalLength (ldf_bndrs ldf) dfun_args
      , Just field <- listToMaybe (drop sel_idx (ldf_fields ldf))
      , Just field' <- substCoreAndCheckCos is_bad_co (zip (ldf_bndrs ldf) dfun_args) (ldf_cos ldf) field
      -> let field_fvs = exprFreeVars field
             unused =
               [ arg
               | (bndr, arg) <- zip (ldf_bndrs ldf) dfun_args
               , isValArg arg
               , not (bndr `elemVarSet` field_fvs)
               ]
         in do
           (res, more_dropped) <-
             resolveLocalDictExpr (fuel - 1) is_bad_co is_rule_head denv local_dfuns field'
           Just (res, inner_dropped ++ unused ++ more_dropped)
    (Var x, args)
      | Just rhs <- lookupVarEnv denv x
      -> resolveLocalDictExpr (fuel - 1) is_bad_co is_rule_head denv local_dfuns (mkApps rhs args)
    _ -> Nothing

-- | De-virtualize local class method selections and local default method
-- instantiations on local dictionary functions while preserving unused
-- context/superclass dictionary arguments, non-positive cast obligations, and
-- rewrite-rule checks.
-- See Note [Totality of class instances and methods].
resolveLocalDictOps
  :: (Coercion -> Bool)
  -> (Id -> Bool)
  -> VarEnv CoreExpr
  -> NameEnv LocalDFun
  -> NameEnv LocalDefault
  -> CoreExpr
  -> CoreExpr
resolveLocalDictOps is_bad_co is_rule_head ev_env local_dfuns local_dms = go 16 ev_env
  where
    go :: Int -> VarEnv CoreExpr -> CoreExpr -> CoreExpr
    go 0 _ expr = expr
    go fuel denv expr = case expr of
      App {} ->
        let (f, args) = collectArgs expr
            args' = map (go fuel denv) args
        in case stripSafeCasts is_bad_co f of
          Just (Var v)
            -- Class selector applied to a local dictionary function.
            | Just cls <- isClassOpId_maybe v
            , classKey cls /= withDictClassKey
            , not (is_rule_head v)
            , Just sel_idx <- List.elemIndex v (classAllSelIds cls)
            , (_, d : post_args) <- break isValArg args'
            , Just (resolved, dropped) <- resolveLocalDictExpr fuel is_bad_co is_rule_head denv local_dfuns d
            , Just (ldf, dfun_args) <- matchLocalDFun is_bad_co local_dfuns (Just cls) resolved
            , equalLength (ldf_bndrs ldf) dfun_args
            , Just field <- listToMaybe (drop sel_idx (ldf_fields ldf))
            , Just field' <- substCoreAndCheckCos is_bad_co (zip (ldf_bndrs ldf) dfun_args) (ldf_cos ldf) field
            -> let field_fvs = exprFreeVars field
                   unused = dropped ++
                     [ arg
                     | (bndr, arg) <- zip (ldf_bndrs ldf) dfun_args
                     , isValArg arg
                     , not (bndr `elemVarSet` field_fvs)
                     ]
               in keepUnusedArgs unused (go (fuel - 1) denv (mkApps field' post_args))

            -- Local default method applied to a local dictionary function.
            | Just ldm <- lookupNameEnv local_dms (idName v)
            , not (is_rule_head v)
            , length args' >= length (ldm_bndrs ldm)
            , let (dm_args, rest_args) = splitAt (length (ldm_bndrs ldm)) args'
            , Just d <- listToMaybe (reverse dm_args)
            , Just (resolved, dropped) <- resolveLocalDictExpr fuel is_bad_co is_rule_head denv local_dfuns d
            , isJust (matchLocalDFun is_bad_co local_dfuns Nothing resolved)
            , let dm_args' = init dm_args ++ [resolved]
            , Just body' <- substCoreAndCheckCos is_bad_co (zip (ldm_bndrs ldm) dm_args') (ldm_cos ldm) (ldm_body ldm)
            -> let body_fvs = exprFreeVars (ldm_body ldm)
                   unused = dropped ++
                     [ arg
                     | (bndr, arg) <- zip (ldm_bndrs ldm) dm_args'
                     , isValArg arg
                     , not (bndr `elemVarSet` body_fvs)
                     ]
               in keepUnusedArgs unused (go (fuel - 1) denv (mkApps body' rest_args))

          _ -> mkApps (go fuel denv f) args'

      Let (NonRec b rhs) body ->
        let rhs' = go fuel denv rhs
            denv'
              | isDictTy (idType b) = extendVarEnv denv b rhs'
              | otherwise           = delVarEnv denv b
            body' = go fuel denv' body
        in if isDictTy (idType b)
             then if not (varOccursFreeIn b body')
                    then body'
                    else floatDictLet b rhs' body'
             else Let (NonRec b rhs') body'

      Let (Rec prs) body ->
        let denv' = delVarEnvList denv (map fst prs)
        in Let (Rec [ (b, go fuel denv' r) | (b, r) <- prs ]) (go fuel denv' body)

      Lam b body ->
        Lam b (go fuel (delVarEnv denv b) body)

      Case scrut b ty alts ->
        let scrut' = go fuel denv scrut
            denv1  = delVarEnv denv b
            goAlt (Alt con bs rhs) = Alt con bs (go fuel (delVarEnvList denv1 bs) rhs)
        in Case scrut' b ty (map goAlt alts)

      Cast e co -> Cast (go fuel denv e) co
      Tick t e  -> Tick t (go fuel denv e)
      Pack t1 t2 e -> Pack t1 t2 (go fuel denv e)
      Unpack tv x pkg body ->
        Unpack tv x (go fuel denv pkg) (go fuel (delVarEnvList denv [tv, x]) body)
      _ -> expr

    -- Float a non-recursive dictionary let inside outer lambdas so
    -- 'splitNodeRhs' exposes all method parameters to size-change analysis.
    floatDictLet b rhs body = case body of
      Lam x inner
        | x /= b
        , not (x `elemVarSet` exprFreeVars rhs)
        -> Lam x (floatDictLet b rhs inner)
      _ -> Let (NonRec b rhs) body

-- | The coverage reason of a pattern-match checker message.
incompleteReason :: DsMessage -> Maybe TotalityReason
incompleteReason msg = case msg of
  DsNonExhaustivePatterns _ _ _ args nablas -> Just $ MissingCases $ case (args, nablas) of
    ([], _)         -> text "the guards do not cover every case"
    (_, nabla : _)  -> pprUncovered nabla (map fst args)
    _               -> text "an incomplete match"
  DsIncompleteRecordSelector name _ _ -> Just (PartialSelector name)
  DsMaxPmCheckModelsReached {}        -> Just (MissingCases (text "the coverage check gave up"))
  _                                   -> Nothing

{- Note [Coverage checking of generated dependent matches]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The typechecker lowers multi-column dependent equations ('compileDepClauseCols'
in GHC.Tc.Gen.Match) and refined single-constructor splits ('split_second_col'
in GHC.Tc.Gen.Match) into nested @HsCase@ match groups whose 'MatchGroupTc'
carries @Generated OtherExpansion SkipPmc@. Normal compilation marks them
@SkipPmc@ to avoid redundant overlap or inaccessible-code warnings on cloned
rows.

Leaving them @SkipPmc@ in 'desugarBinding' causes two problems for totality:
  1. GHC's pattern-match checker does not run on the generated inner cases,
     and 'discard_warnings_if_skip_pmc' in GHC.HsToCore.Match discards
     warnings inside their bodies.
  2. 'allMatchesChecked' sees @SkipPmc@ and returns @False@, so even a
     genuinely exhaustive dependent match is rejected when desugaring emits an
     unreachable @patError@ failure join point.

In the private copy passed to 'desugarBinding', 'enableDepMatchPmc' rewrites
@Generated reason SkipPmc@ to @Generated reason DoPmc@ on every 'MatchGroupTc'
without touching 'tcg_binds' or normal compilation diagnostics. GHC's real
pattern-match checker then verifies every generated match group for
exhaustiveness:
  * Exhaustive dependent matches (including GADT index contradictions proved
    through closed type families and retained equalities) produce zero
    uncovered cases, so 'allMatchesChecked' succeeds and unreachable
    @patError@ join points are ignored.
  * Incomplete dependent matches produce a 'DsNonExhaustivePatterns' warning
    in the private desugaring pass (at the enclosing source span from
    'getSrcSpanDs'), so they are rejected as 'MissingCases'.
  * 'allMatchesChecked' also checks 'exhaustive' directly (rather than
    'isMatchContextPmChecked', which is True for overlap-only contexts such as
    'StmtCtxt') and rejects bindings that already contain an explicit
    'patError' call in the typechecked AST ('hasExplicitPatError', for example
    an open runtime @Type@ case without a catch-all).
-}

-- | Rewrite @SkipPmc@ to @DoPmc@ on 'MatchGroupTc' nodes inside a binding's
-- private totality copy so generated dependent match trees are checked by
-- GHC's pattern-match checker.
-- See Note [Coverage checking of generated dependent matches].
enableDepMatchPmc :: LHsBind GhcTc -> LHsBind GhcTc
enableDepMatchPmc = go
  where
    go :: Data a => a -> a
    go node
      | Just mg <- cast node :: Maybe MatchGroupTc =
          case mg_origin mg of
            Generated reason SkipPmc ->
              fromMaybe node (cast (mg { mg_origin = Generated reason DoPmc }))
            _ -> node
      | hasNoExpr node = node
      | otherwise = gmapT go node

-- | Parts of a typechecked binding that contain no source expression. The
-- generic walks stop there, because types, renamed subtrees, and evidence are large.
hasNoExpr :: Data a => a -> Bool
hasNoExpr node =
  isJust (cast node :: Maybe Type) || isJust (cast node :: Maybe Coercion)
    || isJust (cast node :: Maybe HsWrapper) || isJust (cast node :: Maybe TcEvBinds)
    || isJust (cast node :: Maybe Var) || isJust (cast node :: Maybe SrcSpan)
    || isJust (cast node :: Maybe (HsExpr GhcRn)) || isJust (cast node :: Maybe (Pat GhcRn))
    || isJust (cast node :: Maybe (LHsWcType GhcRn)) || isJust (cast node :: Maybe (LHsSigWcType GhcRn))
    || isJust (cast node :: Maybe (HsPatSigType GhcRn))

-- | The first source occurrence of a name in a binding.
occurrenceSpan :: Name -> LHsBind GhcTc -> Maybe SrcSpan
occurrenceSpan nm bind = case sortBy leftmost_smallest (go bind) of
  sp : _ -> Just sp
  []     -> Nothing
  where
    go :: Data a => a -> [SrcSpan]
    go node
      | Just (L l e) <- (cast node :: Maybe (LHsExpr GhcTc))
      , Just v <- occVar e
      , sameBinder (idName v) = [locA l]
      | hasNoExpr node = []
      | otherwise = concat (gmapQ go node)

    occVar :: HsExpr GhcTc -> Maybe Id
    occVar (HsVar _ (L _ v))       = Just v
    occVar (XExpr (HsRecSelTc fo)) = Just (unLoc (foLabel fo))
    occVar (XExpr (WrapExpr _ e))  = occVar e
    occVar _                       = Nothing

    -- The monomorphic Id of a binding has another Name than the
    -- polymorphic one, but the same occurrence name and binding site.
    sameBinder v = v == nm || (getOccName v == getOccName nm && nameSrcSpan v == nameSrcSpan nm)

-- | Context for the classification of the units of a module.
data ClassifyCtx = ClassifyCtx
  { cc_this_mod :: !Module
  , cc_word_bits :: !Int
    -- ^ Target machine word size in bits for unchecked shift range checks.
  , cc_callback_summary :: Name -> Maybe CallbackSubtermSummary
    -- ^ Locally checked callback flow, independent of the totality verdict.
  , cc_fam_envs :: !FamInstEnvs
  , cc_non_pos  :: !(TyCon -> Bool)
  , cc_assumed_trusted_deps :: !(TyCon -> [Name])
    -- ^ Cached @TRUSTED@-assumed datatype dependencies of each 'TyCon'.
  , cc_same_scc :: !(TyCon -> TyCon -> Bool)
    -- ^ Cached check that two datatypes belong to the same strictly positive SCC.
  , cc_cast_reason :: !(Coercion -> Maybe TotalityReason)
    -- ^ Memoised non-positive coercion check for this module.
  , cc_cast_assumed_trusted :: !(Coercion -> [Name])
    -- ^ Memoised @TRUSTED@-assumed coercion dependency check for this module.
  , cc_rule_heads :: !NameSet
    -- ^ The heads of the rewrite rules of the module that GHC does not trust
  , cc_asserted :: !NameSet
    -- ^ The functions of the module with a TERMINATING pragma
  , cc_trusted :: !NameSet
    -- ^ The functions or foreign imports of the module with a TRUSTED pragma
  , cc_declared_partial :: !NameSet
    -- ^ The functions of the module with a PARTIAL pragma
  , cc_certified :: Name -> Bool
    -- ^ Does the function have a certified source table?
  , cc_source_import :: Name -> Bool
    -- ^ Does the name come from a {-# SOURCE #-} import?
  , cc_imported_totality :: !(Id -> TotalityInfo)
    -- ^ Totality information for an imported identifier after discharging any
    -- resolved pending boot dependencies.
  , cc_rewritten :: Id -> Bool
    -- ^ Can a visible rewrite rule that GHC does not trust replace a call
    -- of this imported function?
  , cc_ev_env :: !(VarEnv CoreExpr)
    -- ^ Acyclic top-level dictionary evidence bindings.
  , cc_local_dfuns :: !(NameEnv LocalDFun)
    -- ^ Local dictionary functions of this module.
  , cc_local_sc_wrappers :: !(NameEnv LocalScWrapper)
    -- ^ Non-recursive local superclass helper bindings ($cp...).
  , cc_dict_footprints :: !(NameEnv DictParamFootprint)
    -- ^ Precomputed per-parameter dictionary footprints for local bindings.
  }

-- | Does a name come from a module that this module imports only through a
-- {-# SOURCE #-} import (directly or transitively)?
-- See Note [Totality of imported functions] and
-- Note [Deferred boot-import totality verdicts].
sourceImported :: TcGblEnv -> Name -> Bool
sourceImported tcg_env n = case nameModule_maybe n of
  Just m ->
    let im      = mkModule (moduleUnitId m) (moduleName m)
        imports = tcg_imports tcg_env
    in case lookupInstalledModuleEnv (imp_direct_dep_mods imports) im of
         Just (_, gwib) -> gwib_isBoot gwib == IsBoot
         Nothing -> case lookupInstalledModuleEnv (imp_boot_mods imports) im of
           Just gwib -> gwib_isBoot gwib == IsBoot
           Nothing   -> False
  Nothing -> False

-- | The functions of the module that a rewrite rule can replace, unless GHC
-- trusts the rules of this unit. See Note [Totality and rewrite rules].
untrustedRuleHeads :: HscEnv -> TcGblEnv -> NameSet
untrustedRuleHeads hsc_env tcg_env
  | bootRuleUnit (hsc_units hsc_env) (moduleUnitId (tcg_mod tcg_env)) = emptyNameSet
  | otherwise = sourceRuleOwners (tcg_rules tcg_env)

-- | Build a predicate telling whether a call of an identifier can be replaced
-- by an untrusted rewrite rule, directly or after inlining exposed unfoldings
-- and active rule right-hand sides ('ruleReach').
-- See Note [Totality and rewrite rules].
mkUntrustedRulePredicate
  :: UnitState
  -> Module
  -> NameSet
  -> RuleEnv
  -> [(TopBinding, BindingCore)]
  -> (Id -> Bool)
mkUntrustedRulePredicate units this_mod rule_heads rule_env entries
  | not has_env_rule = direct_core_rule
  | otherwise        = \v ->
      let nm = idName v
      in if is_ext_imported v
           then if nm `elemNameSet` reach_visited
                  then nm `elemNameSet` reach_tainted
                  else any direct_untrusted (ruleReach rule_env ext_unfolding ext_non_con [v])
           else direct_untrusted v
  where
    vis_orphs = re_visible_orphs rule_env
    has_env_rule =
      not (isEmptyNameSet rule_heads)
      || hasUntrustedVisibleRule units vis_orphs (re_home_rules rule_env)
      || hasUntrustedVisibleRule units vis_orphs (re_eps_rules rule_env)

    direct_core_rule v =
      any (not . trustedClosedRule units) (idCoreRules v)

    direct_untrusted v =
      idName v `elemNameSet` rule_heads
      || any (not . trustedClosedRule units) (getRules rule_env (globaliseId v))

    is_ext_imported v =
      isExternalName (idName v)
      && nameModule_maybe (idName v) /= Just this_mod

    ext_non_con u =
      isId u && isExternalName (idName u) && isNothing (isDataConId_maybe u)

    ext_unfolding u
      | is_ext_imported u = maybeUnfoldingTemplate (realIdUnfolding u)
      | otherwise         = Nothing

    seeds =
      [ u
      | (_, bc) <- entries
      , (_, rhs) <- bc_pairs bc
      , u <- exprSomeFreeVarsList (\x -> ext_non_con x && is_ext_imported x) rhs
      ]

    (reach_visited, reach_tainted) =
      untrustedRuleReachSets rule_env ext_unfolding ext_non_con direct_untrusted seeds

-- | Does a rule base contain at least one visible rewrite rule that GHC does
-- not trust? See Note [Totality and rewrite rules].
hasUntrustedVisibleRule :: UnitState -> ModuleSet -> RuleBase -> Bool
hasUntrustedVisibleRule units vis_orphs rb =
  any (any is_bad) (nonDetEltsUFM rb)
  where
    is_bad r@Rule{ru_orphan = orph, ru_origin = origin} =
      (notOrphan orph || origin `elemModuleSet` vis_orphs)
      && not (trustedClosedRule units r)
    is_bad BuiltinRule{} = False

-- | Precompute which external identifiers reachable through exposed unfoldings
-- and active rule right-hand sides can trigger an untrusted rewrite rule.
-- Returns @(visited, tainted)@.
-- See Note [Totality and rewrite rules].
untrustedRuleReachSets
  :: RuleEnv
  -> (Id -> Maybe CoreExpr)
  -> (Var -> Bool)
  -> (Id -> Bool)
  -> [Id]
  -> (NameSet, NameSet)
untrustedRuleReachSets env unfolding_of follow is_bad seeds = (visited, tainted)
  where
    callees v =
      maybe [] (exprSomeFreeVarsList follow) (unfolding_of v)
      ++ [ u
         | Rule{ru_bndrs = bndrs, ru_rhs = rhs, ru_act = act} <- getRules env (globaliseId v)
         , not (isNeverActive act)
         , let bound = mkVarSet bndrs
         , u <- exprSomeFreeVarsList follow rhs
         , not (u `elemVarSet` bound)
         ]

    (visited, edges) = go emptyNameSet [] seeds
    go !vis acc [] = (vis, acc)
    go !vis acc (v : vs)
      | nm `elemNameSet` vis = go vis acc vs
      | is_bad v             = go (extendNameSet vis nm) ((nm, True, []) : acc) vs
      | otherwise            =
          let nexts = callees v
          in go (extendNameSet vis nm) ((nm, False, map idName nexts) : acc) (nexts ++ vs)
      where
        nm = idName v

    nodes = [ DigraphNode e nm deps | e@(nm, _, deps) <- edges ]
    sccs  = stronglyConnCompFromEdgedVerticesUniq nodes
    tainted = foldl' step emptyNameSet sccs
    step acc scc =
      let ms = flattenSCC scc
      in if any (\(_, bad_here, deps) -> bad_here || any (`elemNameSet` acc) deps) ms
           then extendNameSetList acc [ nm | (nm, _, _) <- ms ]
           else acc

{- Note [Totality and rewrite rules]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A rewrite rule replaces a call of its head by its right-hand side when GHC
optimises. Nothing checks that the two sides are equal, so a rule can make
a total binding loop or fail:
    {-# RULES "loop" forall n. g n = f (Succ n) #-}
makes `f (Succ n) = g n` loop. So the head of a rule of the module is not
total, and neither are its callers. The verdict does not depend on
-fenable-rewrite-rules, because an importing module can optimise the calls.

The check trusts the rules that GHC trusts for closed calls: rules that
are never active, and the rules of the GHC boot libraries (see
Note [Rewrite rules and closed calls] in GHC.Tc.Gen.ClosedEval). A rule of
the module can also have an imported head, and an imported module can have
a rule on an imported function. A call of such a function is not total
either ('cc_rewritten').

An imported wrapper with an exposed unfolding (for example from INLINE or
optimised compilation) can also inline in the client and expose a call to an
underlying helper that a visible orphan or local rule rewrites. Therefore
'mkUntrustedRulePredicate' follows exposed external unfoldings and active
rule right-hand sides ('ruleReach' in GHC.Core.Rules.Trust) whenever the
current module has a local or visible untrusted rule. An OPAQUE wrapper with
no exposed unfolding cannot inline into the client and remains unaffected.
-}

{- Note [Totality of imported functions]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Without hs-boot files, imports are acyclic, so an imported function is
never in a unit of this module and its verdict is final. The checker uses
the verdict that the defining module recorded
(Note [Totality verdicts in interfaces]); it never analyses imported code.
Agda (`funTerminates`) and Idris 2 (`Totality`) use the same model.

  * A recorded total verdict allows the call.
  * A recorded verdict that is not total makes the caller unknown. The
    message gives the recorded reason, one level deep: the record names one
    function or TyCon, and the dump of the defining module has the rest.
  * A function without a verdict, from a module that did not record
    verdicts or from a {-# SOURCE #-} import, makes the caller unknown inside
    the defining module. A boot interface has no bodies, so it has no verdicts.
    When the only unresolved obligations on a binding are {-# SOURCE #-}
    dependencies, the defining module records a deferred pending-boot verdict
    ('VerdictTotalPendingBoot') so downstream modules with real interfaces can
    discharge acyclic module-level boot cycles.
    See Note [Deferred boot-import totality verdicts].
  * A rewrite rule that GHC does not trust can replace a call of an
    imported function (Note [Totality and rewrite rules]).
-}

{- Note [Deferred boot-import totality verdicts]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
An hs-boot file breaks a module-level import cycle (for example, module A
defines a type T and calls B.f through {-# SOURCE #-} B, while module B
imports T from A and defines B.f without calling back into A). At the moment A
compiles, B.hi-boot has no bodies and no totality verdicts, so A cannot verify
A.g as total locally.

When every other obligation on A.g (coverage, strict positivity, local SCT,
unsafe operations, rewrite rules, and non-boot callees) succeeds, A records
'VerdictTotalPendingBoot prov assumps [B.f]' in A.hi while still treating A.g
as unknown ('CallsSourceImport B.f') inside A itself. Any binding with a real
failure (missing cases, non-decreasing recursion, bottom, etc.) never produces
a pending-boot verdict.

When a downstream module C imports A.g, 'resolveBootVerdicts' discharges each
pending boot dependency against the real @.hi@ interface (never @.hi-boot@)
using a memoised DFS with a 'visiting' set:

  1. Acyclic total: if every pending dependency resolves to 'VerdictTotal' with
     zero cycles, no untrusted rewrite rules, and without hitting any binding
     in the current module C, A.g resolves to 'VerdictTotal'.
  2. Assumptions preserved: if any pending dependency resolves to
     'VerdictTotalAssuming' (from TERMINATING or TRUSTED pragmas),
     those assumptions merge faithfully into the discharged verdict.
  3. Sound cycle rejection: if the DFS encounters any name already on the
     active 'visiting' stack (including a double-SOURCE cycle A -> B.hs-boot
     and B -> A.hs-boot), or any dependency whose module is C itself (catching
     direct mutual recursion A -> B.hs-boot and B -> A), or any non-total,
     unknown, unchecked, or rewritten dependency, discharge fails cleanly to
     'VerdictUnknown' or 'VerdictNotTotal'.
  4. Still-boot propagation: if a pending dependency is still only imported
     through {-# SOURCE #-} in C, it remains pending in C's own interface so a
     later module after the boot cycle closes can still discharge it.
-}

-- | Discharge any 'VerdictTotalPendingBoot' verdicts on imported identifiers
-- referenced by this module against the real @.hi@ interfaces of their
-- pending boot dependencies, rejecting any cycle or self-module dependency.
-- See Note [Deferred boot-import totality verdicts].
resolveBootVerdicts
  :: HscEnv
  -> TcGblEnv
  -> ExternalPackageState
  -> UnitState
  -> NameSet
  -> RuleEnv
  -> (Name -> Bool)
  -> VarEnv CoreExpr
  -> [(TopBinding, BindingCore)]
  -> IO (NameEnv TotalityInfo)
resolveBootVerdicts hsc_env tcg_env eps units local_rule_heads rule_env is_source_imp ev_env entries
  | null pending_ids = pure emptyNameEnv
  | otherwise = do
      iface_cache_ref   <- newIORef emptyModuleEnv
      verdict_cache_ref <- newIORef emptyNameEnv
      let go_root acc v = do
            let nm = idName v
            if nm `elemNameEnv` acc
              then pure acc
              else do
                info' <- resolveInfo iface_cache_ref verdict_cache_ref (unitNameSet nm) nm (totalityInfo (idInfo v))
                pure (extendNameEnv acc nm info')
      foldM go_root emptyNameEnv pending_ids
  where
    this_mod  = tcg_semantic_mod tcg_env
    dflags    = hsc_dflags hsc_env
    vis_orphs = re_visible_orphs rule_env

    pending_ids :: [Id]
    pending_ids =
      [ v
      | rhs <- [ e | (_, bc) <- entries, (_, e) <- bc_pairs bc ]
               ++ nonDetEltsUFM ev_env
      , v <- exprSomeFreeVarsList isId rhs
      , isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just this_mod
      , totalityInfoHasPendingBoot (totalityInfo (idInfo v))
      ]

    hasUntrustedRuleOn :: Name -> Maybe Id -> Bool
    hasUntrustedRuleOn nm mb_id =
      nm `elemNameSet` local_rule_heads
      || maybe False (any (not . trustedClosedRule units) . idCoreRules) mb_id
      || any is_bad_rule (fromMaybe [] (lookupUFM (re_home_rules rule_env) (nameUnique nm)))
      || any is_bad_rule (fromMaybe [] (lookupUFM (re_eps_rules rule_env) (nameUnique nm)))
      where
        is_bad_rule r@Rule{ru_orphan = orph, ru_origin = origin} =
          (notOrphan orph || origin `elemModuleSet` vis_orphs)
          && not (trustedClosedRule units r)
        is_bad_rule BuiltinRule{} = False

    resolveInfo
      :: IORef (ModuleEnv (Maybe (NameEnv TotalityInfo)))
      -> IORef (NameEnv TotalityVerdict)
      -> NameSet
      -> Name
      -> TotalityInfo
      -> IO TotalityInfo
    resolveInfo iface_ref ver_ref visiting owner info = case info of
      TotalityUnchecked       -> pure TotalityUnchecked
      TotalityFunInfo v cb fp -> do
        (v', _) <- resolveVerdict iface_ref ver_ref visiting owner v
        pure (totalityFunWithSummaries v' cb fp)
      TotalityDefault v sel   -> do
        (v', _) <- resolveVerdict iface_ref ver_ref visiting owner v
        pure (TotalityDefault v' sel)
      TotalityDFunInfo own fs -> do
        (own', _) <- resolveVerdict iface_ref ver_ref visiting owner own
        fs' <- traverse (resolveField iface_ref ver_ref visiting owner) fs
        pure (TotalityDFunInfo own' fs')

    resolveField iface_ref ver_ref visiting owner fld = case fld of
      DFunField v fp -> do
        (v', _) <- resolveVerdict iface_ref ver_ref visiting owner v
        pure (DFunField v' fp)
      DFunSuperField v sub_fs fp -> do
        (v', _) <- resolveVerdict iface_ref ver_ref visiting owner v
        sub_fs' <- traverse (resolveField iface_ref ver_ref visiting owner) sub_fs
        pure (DFunSuperField v' sub_fs' fp)
      DFunParamField slot path -> pure (DFunParamField slot path)

    resolveVerdict
      :: IORef (ModuleEnv (Maybe (NameEnv TotalityInfo)))
      -> IORef (NameEnv TotalityVerdict)
      -> NameSet
      -> Name
      -> TotalityVerdict
      -> IO (TotalityVerdict, Bool)
    resolveVerdict iface_ref ver_ref visiting owner v = case v of
      VerdictTotalPendingBoot prov0 ta0 boot_deps ->
        goDeps prov0 (fillStrippedAssumptions owner ta0) [] False boot_deps
      other -> pure (other, False)
      where
        goDeps prov ta rem_boot hit_cyc []
          | not (null rem_boot) =
              pure (VerdictTotalPendingBoot prov ta (nubSortNames rem_boot), hit_cyc)
          | not (isEmptyTotalityAssumptions ta) =
              pure (VerdictTotalAssuming ta, hit_cyc)
          | otherwise =
              pure (VerdictTotal prov, hit_cyc)
        goDeps prov ta rem_boot hit_cyc (dep : rest) = do
          (dep_v, dep_cyc) <- resolveBootDep iface_ref ver_ref visiting dep
          let hit_cyc' = hit_cyc || dep_cyc
          case dep_v of
            VerdictTotal p ->
              goDeps (mergeTotalityProv prov p) ta rem_boot hit_cyc' rest
            VerdictTotalAssuming ta2 ->
              goDeps prov (mergeTotalityAssumptions ta (fillStrippedAssumptions dep ta2)) rem_boot hit_cyc' rest
            VerdictTotalPendingBoot p ta2 more_bs ->
              goDeps (mergeTotalityProv prov p)
                     (mergeTotalityAssumptions ta (fillStrippedAssumptions dep ta2))
                     (more_bs ++ rem_boot) hit_cyc' rest
            VerdictNotTotal k c ->
              pure (VerdictNotTotal k c, hit_cyc')
            VerdictUnknown k c ->
              pure (VerdictUnknown k c, hit_cyc')

    resolveBootDep
      :: IORef (ModuleEnv (Maybe (NameEnv TotalityInfo)))
      -> IORef (NameEnv TotalityVerdict)
      -> NameSet
      -> Name
      -> IO (TotalityVerdict, Bool)
    resolveBootDep iface_ref ver_ref visiting dep
      | dep `elemNameSet` visiting =
          pure (VerdictUnknown ReasonSourceImport (Just dep), True)
      | nameModule_maybe dep == Just this_mod =
          pure (VerdictUnknown ReasonSourceImport (Just dep), True)
      | is_source_imp dep =
          pure (VerdictTotalPendingBoot CoreTotalityProv emptyTotalityAssumptions [dep], False)
      | otherwise = do
          cached <- readIORef ver_ref
          case lookupNameEnv cached dep of
            Just v  -> pure (v, False)
            Nothing -> do
              (mb_info, mb_id) <- lookupRealTotalityInfo iface_ref dep
              if hasUntrustedRuleOn dep mb_id
                then do
                  let res = VerdictUnknown ReasonRuleHead (Just dep)
                  modifyIORef' ver_ref (\m -> extendNameEnv m dep res)
                  pure (res, False)
                else case mb_info of
                  Nothing ->
                    pure (VerdictUnknown ReasonSourceImport (Just dep), False)
                  Just TotalityUnchecked ->
                    pure (VerdictUnknown ReasonCallsUnchecked (Just dep), False)
                  Just info -> do
                    let visiting' = extendNameSet visiting dep
                        raw_vs = case info of
                          TotalityFun v           -> [v]
                          TotalityDefault v _     -> [v]
                          TotalityDFunInfo own fs -> own : map dfunFieldWholeVerdict fs
                    (res, hit_cyc) <- resolveAndCombine iface_ref ver_ref visiting' dep raw_vs
                    unless hit_cyc $
                      modifyIORef' ver_ref (\m -> extendNameEnv m dep res)
                    pure (res, hit_cyc)

    resolveAndCombine iface_ref ver_ref visiting dep = go (VerdictTotal CoreTotalityProv) False
      where
        go acc cyc [] = pure (acc, cyc)
        go acc cyc (v : vs) = do
          (v', cyc') <- resolveVerdict iface_ref ver_ref visiting dep v
          let acc'  = combineTwoVerdicts acc v'
              cyc'' = cyc || cyc'
          case acc' of
            VerdictNotTotal {} -> pure (acc', cyc'')
            VerdictUnknown {}  -> pure (acc', cyc'')
            _                  -> go acc' cyc'' vs

    lookupRealTotalityInfo
      :: IORef (ModuleEnv (Maybe (NameEnv TotalityInfo)))
      -> Name
      -> IO (Maybe TotalityInfo, Maybe Id)
    lookupRealTotalityInfo iface_ref dep = case nameModule_maybe dep of
      Nothing -> pure (Nothing, Nothing)
      Just m  -> do
        mb_hmi <- HUG.lookupHugByModule m (hsc_HUG hsc_env)
        case mb_hmi of
          Just hmi
            | not (isHsBootOrSig (mi_hsc_src (hm_iface hmi))) ->
                case lookupTypeEnv (md_types (hm_details hmi)) dep of
                  Just (AnId v) -> pure (Just (totalityInfo (idInfo v)), Just v)
                  _             -> pure (lookupNameEnv (ifaceDeclTotalityEnv (hm_iface hmi)) dep, Nothing)
            | otherwise -> pure (Nothing, Nothing)
          Nothing -> do
            let pte_id = case lookupTypeEnv (eps_PTE eps) dep of
                           Just (AnId v) -> Just v
                           _             -> Nothing
            case pte_id of
              Just v
                | totalityInfo (idInfo v) /= TotalityUnchecked ->
                    pure (Just (totalityInfo (idInfo v)), Just v)
                | Just iface <- lookupModuleEnv (eps_PIT eps) m
                , not (isHsBootOrSig (mi_hsc_src iface)) ->
                    pure (Just TotalityUnchecked, Just v)
              _ ->
                if not (isOneShot (ghcMode dflags))
                   && toUnitId (moduleUnit m) `Set.member` hsc_all_home_unit_ids hsc_env
                  then pure (Nothing, pte_id)
                  else do
                    mb_tbl <- lookupCachedIface iface_ref m
                    pure (mb_tbl >>= (`lookupNameEnv` dep), pte_id)

    lookupCachedIface
      :: IORef (ModuleEnv (Maybe (NameEnv TotalityInfo)))
      -> Module
      -> IO (Maybe (NameEnv TotalityInfo))
    lookupCachedIface iface_ref m
      | isHoleModule m || isInteractiveModule m = pure Nothing
      | Just iface <- lookupModuleEnv (eps_PIT eps) m
      , not (isHsBootOrSig (mi_hsc_src iface)) =
          pure (Just (ifaceDeclTotalityEnv iface))
      | otherwise = do
          cache <- readIORef iface_ref
          case lookupModuleEnv cache m of
            Just res -> pure res
            Nothing  -> case getModuleInstantiation m of
              (installed, Nothing) -> do
                loaded <- findAndReadIface hsc_env (text "totality boot dependency") installed m NotBoot
                let res = case loaded of
                      Succeeded (iface, _)
                        | not (isHsBootOrSig (mi_hsc_src iface)) -> Just (ifaceDeclTotalityEnv iface)
                      _ -> Nothing
                modifyIORef' iface_ref (\c -> extendModuleEnv c m res)
                pure res
              _ -> do
                modifyIORef' iface_ref (\c -> extendModuleEnv c m Nothing)
                pure Nothing

    ifaceDeclTotalityEnv :: ModIface -> NameEnv TotalityInfo
    ifaceDeclTotalityEnv iface = mkNameEnv
      [ (nm, tot)
      | (_, IfaceId { ifName = nm, ifIdTotality = tot }) <- mi_decls iface
      ]

-- | Classify one SCC of top-level bindings (a unit), after the units it
-- depends on, and update local dictionary-function summaries.
-- See Note [Totality of desugared Core] and
-- Note [Per-method dictionary totality footprints].
classifyUnit
  :: ClassifyCtx
  -> (NameEnv TotalityStatus, NameEnv LocalDFunSummary)
  -> SCC (TopBinding, BindingCore)
  -> (NameEnv TotalityStatus, NameEnv LocalDFunSummary)
classifyUnit ctx (status_env, dfun_summaries) scc =
  let status_env'     = extendNameEnvList status_env (analyseUnit ctx status_env dfun_summaries members)
      dfun_summaries' = extendDFunSummaries ctx status_env' dfun_summaries members
  in (status_env', dfun_summaries')
  where
    members = sortBy (\(a, _) (b, _) -> compareTopBinding a b) (flattenSCC scc)

-- | Compute and store 'LocalDFunSummary' entries for any local dictionary
-- functions in a just-classified SCC.
extendDFunSummaries
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFunSummary
  -> [(TopBinding, BindingCore)]
  -> NameEnv LocalDFunSummary
extendDFunSummaries ctx status_env dfun_summaries members =
  extendNameEnvList dfun_summaries
    [ (nm, buildLocalDFunSummary ctx status_env dfun_summaries ldf st)
    | (tb, _) <- members
    , let nm = tbName tb
    , Just ldf <- [lookupNameEnv (cc_local_dfuns ctx) nm]
    , let st = fromMaybe (UnknownTotality UnsupportedBinding) (lookupNameEnv status_env nm)
    ]

{- Note [Totality-checking plugins]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A totality-checking plugin (installed via the 'totalityCheckPlugin' field of
'Plugin') provides a fallback for strongly connected components (SCCs) that
GHC's built-in totality checker classifies as 'UnknownTotality'.

Dispatch invariants:

1. Fallback-only: GHC always runs its built-in coverage, strict positivity,
   and size-change termination checks first. If every binding in an SCC is
   already 'Total', 'TotalAssuming', or 'NotTotal' (definite partiality from
   an explicit PARTIAL pragma or an unconditional bottom), GHC does not call
   any totality-checking plugin. A plugin never overrides a built-in total
   verdict or a definite partiality verdict.
2. Three-way outcome ('TotalityPluginResult'):
   - 'TotalityPluginTotal prov': certifies the SCC as total under a non-empty,
     trimmed provenance label @prov@ (parallel to @UnivCo (PluginProv prov)@)
     and stops the plugin chain. An empty or whitespace-only label is ignored
     so a plugin cannot forge 'CoreTotalityProv'.
   - 'TotalityPluginNotTotal prov doc': refutes the SCC as definitely partial
     ('NotTotal (PluginRefuted prov doc)') and stops the plugin chain.
   - 'TotalityPluginUnknown': defers to the next installed plugin, or keeps
     GHC's 'UnknownTotality' verdict if all plugins return unknown.
3. Transitive provenance and TERMINATING preservation: When a plugin certifies
   an SCC, GHC merges @mkPluginTotalityProv prov@ with the 'TotalityProvenance'
   of all upstream local and imported callees. If any upstream callee carries
   'VerdictTotalAssuming', GHC preserves 'TotalAssuming' so a plugin cannot
   silently erase an upstream TERMINATING assumption. Subsequent local and
   cross-module callers inherit 'PluginTotalityProv' transitively through
   'WalkOut.wo_prov' and interface verdicts ('VerdictTotal !TotalityProvenance').
4. Exception-safe lifecycle: 'withTotalityPlugins' wraps each plugin's
   'totalityPluginInit' and 'totalityPluginStop' in 'Control.Exception.bracket'
   so external solver resources are released even on exceptions.
5. Zero-cost fast path: When no 'totalityCheckPlugin' is installed, GHC runs
   the pure 'classifyUnit' fold directly without entering 'IO' per SCC.
-}

-- | Acquire and release per-module state for all active totality plugins.
-- See Note [Totality-checking plugins].
withTotalityPlugins
  :: HscEnv
  -> [TotalityCheckPlugin]
  -> ([TotalityCheckCtx -> [TcTypes.TotalityBinding] -> IO TotalityPluginResult] -> IO a)
  -> IO a
withTotalityPlugins _ [] k = k []
withTotalityPlugins hsc_env (TotalityCheckPlugin init_fn check_fn stop_fn : rest) k =
  bracket (init_fn hsc_env) stop_fn $ \st ->
    withTotalityPlugins hsc_env rest $ \rest_checks ->
      k (check_fn st : rest_checks)

-- | Extract a single 'TotalityVerdict' from an identifier's recorded
-- 'TotalityInfo', if present.
idRecordedVerdict :: Id -> Maybe TotalityVerdict
idRecordedVerdict = idRecordedVerdictWith (totalityInfo . idInfo)

idRecordedVerdictWith :: (Id -> TotalityInfo) -> Id -> Maybe TotalityVerdict
idRecordedVerdictWith get_info v = case get_info v of
  TotalityFun ver         -> Just ver
  TotalityDefault ver _   -> Just ver
  TotalityDFunInfo own fs -> Just (foldl' combineTwoVerdicts own (map dfunFieldWholeVerdict fs))
  TotalityUnchecked       -> Nothing

-- | Pre-collect recorded verdicts of all free imported identifiers appearing in
-- desugared module bindings (covering both home-unit and package imports).
collectImportedVerdicts :: (Id -> TotalityInfo) -> [(TopBinding, BindingCore)] -> NameEnv TotalityVerdict
collectImportedVerdicts get_info entries = mkNameEnv
  [ (idName v, ver)
  | (_, bc) <- entries
  , (_, rhs) <- bc_pairs bc
  , v <- exprSomeFreeVarsList isId rhs
  , Just ver <- [idRecordedVerdictWith get_info v]
  ]

-- | Trim leading and trailing whitespace from a plugin provenance label.
trimPluginProv :: String -> String
trimPluginProv = dropWhile isSpace . reverse . dropWhile isSpace . reverse

-- | Classify one SCC with fallback dispatch to installed totality plugins.
-- See Note [Totality-checking plugins].
classifyUnitWithPlugins
  :: HscEnv
  -> TcGblEnv
  -> ExternalPackageState
  -> NameEnv TotalityVerdict
  -> ClassifyCtx
  -> [TotalityCheckCtx -> [TcTypes.TotalityBinding] -> IO TotalityPluginResult]
  -> (NameEnv TotalityStatus, NameEnv LocalDFunSummary)
  -> SCC (TopBinding, BindingCore)
  -> IO (NameEnv TotalityStatus, NameEnv LocalDFunSummary)
classifyUnitWithPlugins hsc_env tcg_env eps imported_verdicts ctx plugins (status_env, dfun_summaries) scc = do
  let members       = sortBy (\(a, _) (b, _) -> compareTopBinding a b) (flattenSCC scc)
      builtin_pairs = analyseUnit ctx status_env dfun_summaries members
      unknowns      = [ (nm, r) | (nm, UnknownTotality r) <- builtin_pairs ]
      has_not_total = any (\(_, st) -> case st of { NotTotal _ -> True; _ -> False }) builtin_pairs
  if null unknowns || has_not_total
    then do
      let status_env'     = extendNameEnvList status_env builtin_pairs
          dfun_summaries' = extendDFunSummaries ctx status_env' dfun_summaries members
      pure (status_env', dfun_summaries')
    else do
      let (_, primary_r) = List.minimumBy (comparing (reasonRank . snd)) unknowns
          lookup_verdict nm
            | Just st <- lookupNameEnv status_env nm = Just (verdictOf st)
            | Just ver <- lookupNameEnv imported_verdicts nm = Just ver
            | Just (AnId v) <- lookupTypeEnv (eps_PTE eps) nm = idRecordedVerdict v
            | Just (AnId v) <- lookupTypeEnv (tcg_type_env tcg_env) nm = idRecordedVerdict v
            | otherwise = Nothing
          plugin_ctx = TotalityCheckCtx
            { tcc_hsc_env        = hsc_env
            , tcc_tcg_env        = tcg_env
            , tcc_lookup_verdict = lookup_verdict
            , tcc_builtin_reason = (reasonKind primary_r, ppr primary_r)
            }
          bindings = sccTotalityBindings members
      res <- runPlugins plugins plugin_ctx bindings
      let final_pairs     = applyPluginResult members lookup_verdict builtin_pairs res
          status_env'     = extendNameEnvList status_env final_pairs
          dfun_summaries' = extendDFunSummaries ctx status_env' dfun_summaries members
      pure (status_env', dfun_summaries')
  where
    runPlugins [] _ _ = pure TotalityPluginUnknown
    runPlugins (check_fn : rest) pctx bs = do
      r <- check_fn pctx bs
      case r of
        TotalityPluginUnknown -> runPlugins rest pctx bs
        TotalityPluginTotal raw_prov
          | null (trimPluginProv raw_prov) -> runPlugins rest pctx bs
          | otherwise -> pure (TotalityPluginTotal (trimPluginProv raw_prov))
        TotalityPluginNotTotal raw_prov msg ->
          let prov = case trimPluginProv raw_prov of
                       "" -> "unnamed"
                       s  -> s
          in pure (TotalityPluginNotTotal prov msg)

    sccTotalityBindings members = go emptyNameSet members
      where
        go _ [] = []
        go seen ((tb, bc) : rest) =
          let (seen', here) = go_pairs seen tb (bc_pairs bc)
          in here ++ go seen' rest
        go_pairs seen _ [] = (seen, [])
        go_pairs seen tb ((b, rhs) : ps)
          | idName b `elemNameSet` seen = go_pairs seen tb ps
          | otherwise =
              let (seen', rest') = go_pairs (extendNameSet seen (idName b)) tb ps
                  binding = TcTypes.TotalityBinding
                    { TcTypes.tbId          = b
                    , TcTypes.tbExpr        = rhs
                    , TcTypes.tbSpan        = tbSpan tb
                    , TcTypes.tbUserBinding = tbUser tb
                    }
              in (seen', binding : rest')

    applyPluginResult _ _ builtin_pairs TotalityPluginUnknown = builtin_pairs
    applyPluginResult _ _ builtin_pairs (TotalityPluginNotTotal prov msg) =
      [ (nm, case st of
               UnknownTotality _ -> NotTotal (PluginRefuted prov msg)
               other             -> other)
      | (nm, st) <- builtin_pairs
      ]
    applyPluginResult members lookup_verdict builtin_pairs (TotalityPluginTotal prov) =
      let scc_names = mkNameSet (map (tbName . fst) members)
          callees =
            [ idName v
            | (_, bc) <- members
            , (_, rhs) <- bc_pairs bc
            , v <- exprSomeFreeVarsList isId rhs
            , not (idName v `elemNameSet` scc_names)
            ]
          (callee_prov, callee_assumed) = foldl' accum (CoreTotalityProv, emptyTotalityAssumptions) callees
          accum (p_acc, a_acc) nm = case lookup_verdict nm of
            Just (VerdictTotal p)          -> (mergeTotalityProv p_acc p, a_acc)
            Just (VerdictTotalAssuming ta) ->
              (p_acc, mergeTotalityAssumptions a_acc (fillStrippedAssumptions nm ta))
            _                              -> (p_acc, a_acc)
          new_status
            | not (isEmptyTotalityAssumptions callee_assumed) = TotalAssuming callee_assumed
            | otherwise = Total (mergeTotalityProv (mkPluginTotalityProv prov) callee_prov)
      in [ (nm, case st of
                  UnknownTotality _ -> new_status
                  other             -> other)
         | (nm, st) <- builtin_pairs
         ]

-- | The parameters of a node: how many come from the enclosing node, and how
-- many are its own. See Note [Totality of desugared Core].
data NodeShape = NodeShape
  { ns_prefix :: !Int
  , ns_arity  :: !Int
  }

-- | A node of a unit, ready to walk.
data NodeDef = NodeDef
  { nd_var         :: !Id
  , nd_body        :: !CoreExpr
  , nd_env         :: !WalkEnv
  , nd_extra       :: ![BadItem]
    -- ^ Reasons that do not come from the walk, such as missing cases
  , nd_extra_assumed :: !TotalityAssumptions
    -- ^ Pragma assumptions from outer casts on the node RHS
  , nd_asserted_by :: !(Maybe Name)
    -- ^ The enclosing top-level TERMINATING binding, if any
  , nd_trusted_by  :: !(Maybe Name)
    -- ^ The enclosing top-level TRUSTED binding, if any
  }

-- | The walk environment of one node.
data WalkEnv = WalkEnv
  { we_self       :: !Id
  , we_pats       :: ![SizePat]
  , we_aliases    :: !(VarEnv Id)
  , we_dict_exprs :: !(VarEnv CoreExpr)
    -- ^ Local non-recursive dictionary bindings deferred until use so direct
    -- method selection and per-method footprints check only the projected
    -- fields of a dictionary function.
    -- See Note [Per-method dictionary totality footprints].
  , we_known      :: !(VarEnv (DataCon, [Id]))
  , we_ho_funs    :: !(VarEnv Id)
    -- ^ Higher-order recursive fields (satisfying 'isHoRecField') and partial
    -- applications thereof, mapped to the originating pattern-bound field.
    -- Applying a variable in this map to value arguments produces a strict
    -- structural subterm of that originating field's constructor pattern.
    -- See Note [Higher-order structural subterms and Acc].
  , we_ho_vals    :: !(VarEnv Id)
    -- ^ Non-function inductive subterm values obtained by fully applying a
    -- 'we_ho_funs' variable or by projecting a direct first-order same-SCC
    -- inductive field from a 'we_ho_vals' value. Never consulted as a
    -- function head.
    -- See Note [Higher-order structural subterms and Acc].
  , we_subterms   :: !(VarEnv SizeArg)
    -- ^ Non-function callback parameters and fields projected from them,
    -- mapped to their structural size bound (such as 'ArgElemOf').
    -- See Note [Parametric higher-order callback subterms].
  , we_nodes            :: !(VarEnv NodeShape)
  , we_checked          :: Bool
  , we_allow_type_error :: !Bool
    -- ^ 'True' inside a certified type-valued function (large elimination),
    -- whose desugared RHS uses @typeError "evaluated type expression"#@.
  , we_bound            :: !VarSet
    -- ^ The variables that the top-level binding binds. Other free
    -- variables that are not top-level bindings are evidence bindings of
    -- the module.
  }

-- | One call of a node of the unit.
data CallSite = CallSite
  { cs_caller :: !Id
  , cs_callee :: !Id
  , cs_pats   :: ![SizePat]
  , cs_args   :: ![SizeArg]
  }

-- | A lazy obligation recorded during 'walkNode'. Deferred cast checks are
-- skipped in 'resolveBestReason' as soon as an earlier obligation of rank
-- @<= 3@ is found, because 'castReason' can only return 'NonPositiveType'
-- (rank 3).
data BadItem
  = BadReason !TotalityReason
  | BadCast !Coercion

-- | Select the earliest obligation with minimal 'reasonRank', matching
-- @minimumBy (comparing reasonRank)@ while avoiding redundant coercion checks
-- once a reason of rank @<= 3@ is already present.
resolveBestReason :: ClassifyCtx -> [BadItem] -> Maybe TotalityReason
resolveBestReason ctx = go Nothing
  where
    go best [] = best
    go best (BadReason r : rest) = case best of
      Just b | reasonRank r >= reasonRank b -> go best rest
      _                                     -> go (Just r) rest
    go best (BadCast co : rest) = case best of
      Just b | reasonRank b <= 3 -> go best rest
      _ -> case castReason ctx co of
        Just r  -> go (Just r) rest
        Nothing -> go best rest

-- | Short-circuiting test for whether @target@ occurs free as a value variable
-- in @expr@, avoiding building a full 'VarSet' for large nested @let@ bodies.
varOccursFreeIn :: Id -> CoreExpr -> Bool
varOccursFreeIn target = go
  where
    go (Var v)           = v == target
    go (Lit _)           = False
    go (Type _)          = False
    go (Coercion _)      = False
    go (App f a)         = go f || go a
    go (Lam b body)      = b /= target && go body
    go (Let (NonRec b r) body) = go r || (b /= target && go body)
    go (Let (Rec prs) body)
      | any ((== target) . fst) prs = False
      | otherwise                   = any (go . snd) prs || go body
    go (Case scrut b _ alts) =
      go scrut || (b /= target && any goAlt alts)
    go (Cast e _)        = go e
    go (Tick _ e)        = go e
    go (Pack _ _ e)      = go e
    go (Unpack _ x p b)  = go p || (x /= target && go b)

    goAlt (Alt _ bs rhs) = notElem target bs && go rhs

-- | What the walk of a node finds.
data WalkOut = WalkOut
  { wo_bad     :: [BadItem]
  , wo_assumed :: !TotalityAssumptions
  , wo_boot    :: [Name]
  , wo_prov    :: !TotalityProvenance
  , wo_calls   :: [CallSite]
  , wo_refs    :: [Id]
  , wo_vals    :: [Id]
  , wo_defs    :: [NodeDef]
  }

instance Semi.Semigroup WalkOut where
  (<>) = andOut

-- | Combine the findings of two walks.
andOut :: WalkOut -> WalkOut -> WalkOut
andOut (WalkOut a1 m1 bo1 p1 b1 c1 d1 e1) (WalkOut a2 m2 bo2 p2 b2 c2 d2 e2) =
  WalkOut (a1 ++ a2) (mergeTotalityAssumptions m1 m2) (bo1 ++ bo2) (mergeTotalityProv p1 p2) (b1 ++ b2) (c1 ++ c2) (d1 ++ d2) (e1 ++ e2)

instance Monoid WalkOut where
  mempty = WalkOut [] emptyTotalityAssumptions [] CoreTotalityProv [] [] [] []

bad :: TotalityReason -> WalkOut
bad r = mempty { wo_bad = [BadReason r] }

badCast :: Coercion -> WalkOut
badCast co = mempty { wo_bad = [BadCast co] }

assumed :: TotalityAssumptions -> WalkOut
assumed ta = mempty { wo_assumed = ta }

assumedTrusted :: [Name] -> WalkOut
assumedTrusted [] = mempty
assumedTrusted ns = mempty { wo_assumed = trustedAssumptions ns }

pendingBoot :: [Name] -> WalkOut
pendingBoot [] = mempty
pendingBoot ns = mempty { wo_boot = ns }

provOut :: TotalityProvenance -> WalkOut
provOut CoreTotalityProv = mempty
provOut p                = mempty { wo_prov = p }

-- | Sort and deduplicate names deterministically by 'stableNameCmp'.
nubSortNames :: [Name] -> [Name]
nubSortNames = dedup . sortBy stableNameCmp
  where
    dedup []       = []
    dedup [x]      = [x]
    dedup (x:y:xs)
      | x == y     = dedup (y:xs)
      | otherwise  = x : dedup (y:xs)

-- | Is this the type of a type-valued function (large elimination)?
isLargeElim :: Type -> Bool
isLargeElim ty = tcIsLiftedTypeKind (resultType ty)
  where
    resultType t = case coreFullView t of
      ForAllTy _ _ body  -> resultType body
      FunTy _ _ _ _ body -> resultType body
      DepFunTy _ _ body  -> resultType body
      DepDictTy _ body   -> resultType body
      other              -> other

-- | Test whether a Core expression unconditionally evaluates to bottom
-- without branching on any argument (peeling outer lambdas, casts, ticks,
-- non-recursive let wrappers, and inspecting either the scrutinee or all
-- alternatives of a non-empty case). Branch-local bottoms inside multi-branch
-- cases return 'False' so refinement plugins can prove unreachable branches.
isUnconditionalBottomExpr :: Bool -> CoreExpr -> Bool
isUnconditionalBottomExpr allow_type_error = go emptyVarSet
  where
    go bl (Lam _ body)         = go bl body
    go bl (Cast inner _)       = go bl inner
    go bl (Tick _ inner)       = go bl inner
    go bl (Let (NonRec b r) bdy) =
      let bl' = if go bl r then extendVarSet bl b else bl
      in go bl' bdy
    go bl (Let (Rec _) bdy)    = go bl bdy
    go bl (Case scrut _ _ alts) =
      go bl scrut || (not (null alts) && all (\(Alt _ _ rhs) -> go bl rhs) alts)
    go bl expr                 = case collectArgs expr of
      (f, _) -> case peelHeadVar f of
        Just v -> v `elemVarSet` bl || isUnconditionalBottomId allow_type_error v
        Nothing -> False

    peelHeadVar (Var v)      = Just v
    peelHeadVar (Cast e _)   = peelHeadVar e
    peelHeadVar (Tick _ e)   = peelHeadVar e
    peelHeadVar _            = Nothing

    isUnconditionalBottomId allow_te v
      | v `hasKey` typeErrorIdKey = not allow_te
      | v `hasKey` patErrorIdKey
        || v `hasKey` recConErrorIdKey
        || v `hasKey` recSelErrorIdKey = True
      | isKnownErrBottomName (idName v) = True
      | isRecordedNotTotal v = True
      | isUncheckedDeadEndId v = True
      | otherwise = False

    -- Recognise GHC.Internal.Err bottoming functions even at -O0 where
    -- -fignore-interface-pragmas drops their strictness signatures.
    isKnownErrBottomName nm =
      nameModule_maybe nm == Just gHC_INTERNAL_ERR
      && occNameFS (getOccName nm) `elem`
           [ fsLit "error"
           , fsLit "errorWithoutStackTrace"
           , fsLit "undefined"
           , fsLit "absentErr"
           ]

    isRecordedNotTotal v = case totalityInfo (idInfo v) of
      TotalityFun (VerdictNotTotal _ _) -> True
      _                                 -> False

{- Note [Recorded verdicts take precedence over demand signatures]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
At @-O0@, @-fignore-interface-pragmas@ drops imported strictness signatures,
so 'isDeadEndId' returns False for imported bindings such as
@GHC.Internal.STM.retry@. At @-O1@, 'isDeadEndId' returns True for both empty-
case eliminators (such as @absurd :: Void -> a@) and imported bindings whose
recorded verdict is @VerdictUnknown@ (such as @retry@) or @VerdictNotTotal@.

Consult 'isDeadEndId' only when 'totalityInfo' is 'TotalityUnchecked' (for
example primitive operations such as @raise#@ and @retry#@, whose built-in
demand signatures do not depend on @-O0@ vs @-O1@, and imports compiled without
@-fwrite-totality@). Any identifier with a recorded verdict uses that verdict
directly, keeping totality classification consistent across @-O0@ and @-O1@.
-}

{- Note [Totality of Unsatisfiable]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
@GHC.Internal.TypeError.unsatisfiable :: Unsatisfiable msg => a@ is the
constraint-level counterpart of @absurd :: Void -> a@. GHC forbids user
instances of @Unsatisfiable@, so no total expression can construct an
@Unsatisfiable@ dictionary. Treating @unsatisfiable@ as total in 'idOut'
allows methods of @instance Unsatisfiable msg => C T@ declarations to verify
as total, while any caller that attempts to pass a forged dictionary (using
@error@, @unsafeCoerce@, or @withDict@) is still rejected when 'walkHead'
checks the argument.
-}

-- | Is @v@ a bottoming identifier with no recorded totality verdict?
-- See Note [Recorded verdicts take precedence over demand signatures].
isUncheckedDeadEndId :: Id -> Bool
isUncheckedDeadEndId v = case totalityInfo (idInfo v) of
  TotalityUnchecked -> isDeadEndId v
  _                 -> False

-- | Classify the members of one unit. See Note [Totality of desugared Core].
analyseUnit
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFunSummary
  -> [(TopBinding, BindingCore)]
  -> [(Name, TotalityStatus)]
analyseUnit ctx status_env dfun_summaries members =
  [ (tbName tb, status)
  | (tb, bc) <- members
  , let status = case bc_coverage bc of
          Just r | null (bc_pairs bc) ->
            if tbName tb `elemNameSet` cc_declared_partial ctx
              then NotTotal r
              else if tbName tb `elemNameSet` cc_trusted ctx
                then TotalAssuming (trustedAssumptions [tbName tb])
                else UnknownTotality r
          _ -> case [ b | (b, _) <- bc_pairs bc, idName b == tbName tb ] of
                 b : _ -> fromMaybe (UnknownTotality UnsupportedBinding) (lookupVarEnv node_status b)
                 []
                   | tbName tb `elemNameSet` cc_trusted ctx
                   , not (tbName tb `elemNameSet` cc_declared_partial ctx) ->
                       TotalAssuming (trustedAssumptions [tbName tb])
                   | otherwise -> UnknownTotality UnsupportedBinding
  ]
  where
    -- The pairs of all members, once each: the members of a pattern
    -- binding share one desugaring.
    top_pairs :: [(Id, CoreExpr, BindingCore)]
    top_pairs = go emptyNameSet [ (b, rhs, bc) | (_, bc) <- members, (b, rhs) <- bc_pairs bc ]
      where
        go _ [] = []
        go seen (p@(b, _, _) : ps)
          | idName b `elemNameSet` seen = go seen ps
          | otherwise = p : go (extendNameSet seen (idName b)) ps

    -- The node that a call of a top-level binding calls, with its shape. A
    -- binding that is only a cast of another one, as the desugarer makes for
    -- some signatures, stands for that one, provided the alias has no own
    -- totality obligations (non-positive cast, coverage failure, rewrite rule,
    -- TERMINATING pragma, or large-elimination status).
    top_shapes :: NameEnv (Id, NodeShape)
    top_shapes = mkNameEnv [ (idName b, target emptyVarSet b rhs bc) | (b, rhs, bc) <- top_pairs ]
      where
        info = mkVarEnv [ (b, (rhs, bc)) | (b, rhs, bc) <- top_pairs ]
        hasOwnObligation b rhs_cos bc =
          any (isJust . castReason ctx) rhs_cos
          || any (not . null . cc_cast_assumed_trusted ctx) rhs_cos
          || isJust (bc_coverage bc)
          || not (bc_checked bc)
          || any (\(_, bc') -> isJust (bc_coverage bc'))
               [ (tb, bc') | (tb, bc') <- members, tbName tb == idName b ]
          || idName b `elemNameSet` cc_rule_heads ctx
          || cc_rewritten ctx b
          || idName b `elemNameSet` cc_asserted ctx
          || idName b `elemNameSet` cc_trusted ctx
          || isLargeElim (idType b)
        -- The set stops a cycle of aliases such as @x = y; y = x@.
        target seen b rhs bc = case splitNodeParams rhs of
          (rhs_cos, [], Var y)
            | not (hasOwnObligation b rhs_cos bc)
            , not (y `elemVarSet` seen')
            , Just (rhs', bc') <- lookupVarEnv info y
            -> target seen' y rhs' bc'
          (_, bndrs, _) -> (b, NodeShape 0 (length (filter isId bndrs)))
          where seen' = extendVarSet seen b

    top_defs =
      [ NodeDef
          { nd_var   = b
          , nd_body  = inner
          , nd_env   = WalkEnv
              { we_self       = b
              , we_pats       = map SizeVar own
              , we_aliases    = emptyVarEnv
              , we_dict_exprs = emptyVarEnv
              , we_known      = emptyVarEnv
              , we_ho_funs    = emptyVarEnv
              , we_ho_vals    = emptyVarEnv
              , we_subterms   = emptyVarEnv
              , we_nodes      = emptyVarEnv
              , we_checked    = bc_checked bc
              , we_allow_type_error = isLargeElim (idType b) && cc_certified ctx (idName b)
              , we_bound      = mkVarSet own
              }
          , nd_extra = [ BadReason r | (tb, bc') <- members, tbName tb == idName b, Just r <- [bc_coverage bc'] ]
                       ++ [ BadReason UncheckedLargeElim | isLargeElim (idType b), not (cc_certified ctx (idName b)) ]
                       ++ [ BadReason RuleHead | idName b `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx b ]
                       ++ map BadCast rhs_cos
          , nd_extra_assumed = case concatMap (cc_cast_assumed_trusted ctx) rhs_cos of
              [] -> emptyTotalityAssumptions
              ns -> trustedAssumptions ns
          , nd_asserted_by = if idName b `elemNameSet` cc_asserted ctx
                             then Just (idName b)
                             else Nothing
          , nd_trusted_by = if idName b `elemNameSet` cc_trusted ctx
                            then Just (idName b)
                            else Nothing
          }
      | (b, rhs, bc) <- top_pairs
      , let (rhs_cos, bndrs, inner) = splitNodeParams rhs
            own = filter isId bndrs
      ]

    walked :: [(NodeDef, WalkOut)]
    walked = go top_defs
      where
        go [] = []
        go (d : ds) = let out = walkNode ctx status_env dfun_summaries top_shapes d
                      in (d, out) : go (wo_defs out ++ ds)

    order :: VarEnv Int
    order = mkVarEnv [ (nd_var d, i) | (i, (d, _)) <- zip [0 ..] walked ]

    node_sccs = stronglyConnCompFromEdgedVerticesUniq
      [ DigraphNode dw (nd_var d) (filter (isJust . lookupVarEnv order) (wo_refs out))
      | dw@(d, out) <- walked ]

    node_status :: VarEnv TotalityStatus
    node_status = foldl' classifyNodeScc emptyVarEnv node_sccs

    classifyNodeScc acc scc =
      let ms      = sortBy (comparing (\(d, _) -> lookupVarEnv order (nd_var d))) (flattenSCC scc)
          in_scc  = mkVarSet (map (nd_var . fst) ms)
          callee_bad out =
            [ CallsNotTotal (idName v) r
            | v <- wo_refs out
            , not (v `elemVarSet` in_scc)
            , Just st <- [lookupVarEnv acc v]
            , case st of { TotalPendingBoot {} -> False; _ -> True }
            , Just r  <- [statusReason st] ]
          own (d, out)
            | any isLargeElimReason (nd_extra d) = Just UncheckedLargeElim
            | otherwise = resolveBestReason ctx (nd_extra d ++ wo_bad out ++ map BadReason (callee_bad out))
          isLargeElimReason (BadReason UncheckedLargeElim) = True
          isLargeElimReason _                              = False
          owns = [ (d, r) | m@(d, _) <- ms, isNothing (nd_trusted_by d), Just r <- [own m] ]
          all_asserted = all (\m -> isJust (nd_asserted_by (fst m)) || isJust (nd_trusted_by (fst m))) ms
          scc_assumed =
            foldl' mergeTotalityAssumptions emptyTotalityAssumptions $
              [ terminatingAssumptions [nm] | (d, _) <- ms, Just nm <- [nd_asserted_by d] ]
              ++ [ trustedAssumptions [nm] | (d, _) <- ms, Just nm <- [nd_trusted_by d] ]
              ++ [ nd_extra_assumed d | (d, _) <- ms ]
              ++ [ wo_assumed out | (_, out) <- ms ]
              ++ [ ta
                 | (_, out) <- ms
                 , v <- wo_refs out
                 , not (v `elemVarSet` in_scc)
                 , Just st <- [lookupVarEnv acc v]
                 , Just ta <- [case st of
                                 TotalAssuming t        -> Just t
                                 TotalPendingBoot _ t _ -> Just t
                                 _                      -> Nothing] ]
          scc_boot = nubSortNames $
            concat [ wo_boot out | (_, out) <- ms ]
            ++ concat [ bs
                      | (_, out) <- ms
                      , v <- wo_refs out
                      , not (v `elemVarSet` in_scc)
                      , Just (TotalPendingBoot _ _ bs) <- [lookupVarEnv acc v] ]
          scc_prov =
            foldl' mergeTotalityProv CoreTotalityProv $
              [ wo_prov out | (_, out) <- ms ]
              ++ [ p
                 | (_, out) <- ms
                 , v <- wo_refs out
                 , not (v `elemVarSet` in_scc)
                 , Just st <- [lookupVarEnv acc v]
                 , Just p  <- [case st of
                                 Total pr                -> Just pr
                                 TotalPendingBoot pr _ _ -> Just pr
                                 _                       -> Nothing] ]
          withAssumed (Total p)
            | not (null scc_boot) =
                TotalPendingBoot (mergeTotalityProv p scc_prov) scc_assumed scc_boot
            | not (isEmptyTotalityAssumptions scc_assumed) = TotalAssuming scc_assumed
            | otherwise = Total (mergeTotalityProv p scc_prov)
          withAssumed s = s
          failStatus d r
            | idName (nd_var d) `elemNameSet` cc_declared_partial ctx
              || isUnconditionalBottomExpr (we_allow_type_error (nd_env d)) (nd_body d)
            = NotTotal r
            | otherwise
            = UnknownTotality r
          escapes = [ v | (_, out) <- ms, v <- wo_vals out, v `elemVarSet` in_scc ]
          cyclic = case scc of
            CyclicSCC {} -> True
            AcyclicSCC _ -> False
          calls = [ c | (_, out) <- ms, c <- wo_calls out, cs_callee c `elemVarSet` in_scc ]
          trustedResult d
            | Just nm <- nd_trusted_by d =
                if idName (nd_var d) `elemNameSet` cc_declared_partial ctx
                  then Just (NotTotal DeclaredPartial)
                  else Just (TotalAssuming (mergeTotalityAssumptions (trustedAssumptions [nm]) scc_assumed))
            | otherwise = Nothing
          verdict
            | (d0, r0) : _ <- owns =
                \d -> fromMaybe
                        (case lookup (nd_var d) [ (nd_var d', r) | (d', r) <- owns ] of
                           Just r  -> failStatus d r
                           Nothing -> failStatus d (CallsNotTotal (idName (nd_var d0)) r0))
                        (trustedResult d)
            | not all_asserted, v : _ <- escapes =
                \d -> fromMaybe (failStatus d (EscapingRecursion (idName v))) (trustedResult d)
            | cyclic, not all_asserted =
                let status = sizeChangeStatus ms calls
                in \d -> fromMaybe
                           (case status of
                              UnknownTotality r -> failStatus d (startCycleReason (idName (nd_var d)) r)
                              _ | idName (nd_var d) `elemNameSet` cc_declared_partial ctx
                                -> NotTotal DeclaredPartial
                              _ -> withAssumed status)
                           (trustedResult d)
            | otherwise = \d ->
                fromMaybe
                  (if idName (nd_var d) `elemNameSet` cc_declared_partial ctx
                     then NotTotal DeclaredPartial
                     else withAssumed (Total CoreTotalityProv))
                  (trustedResult d)
      in foldl' (\m (d, _) -> extendVarEnv m (nd_var d) (verdict d)) acc ms

    sizeChangeStatus ms calls =
      let idx = mkVarEnv [ (nd_var d, i) | (i, (d, _)) <- zip [0 :: Int ..] ms ]
          ix v = fromMaybe 0 (lookupVarEnv idx v)
          mkGraphs opts =
            [ callGraph opts (ix (cs_caller c)) (cs_pats c) (ix (cs_callee c)) (cs_args c)
            | c <- calls ]
          -- Try without call contexts first (a sound over-approximation) to
          -- avoid C x C shape blowup on large ADTs before refining with contexts.
          verdict = case sizeChange (mkGraphs extendedNoContextSct) of
            SctTerminates -> SctTerminates
            _             -> sizeChange (mkGraphs extendedSct)
      in case verdict of
           SctTerminates -> Total CoreTotalityProv
           SctTooLarge   -> UnknownTotality TooManyGraphs
           SctNoDecrease _ path ->
             let path_calls = [ c | i <- path, Just c <- [listToMaybe (drop i calls)] ]
                 names = case path_calls of
                   c : _ -> idName (cs_caller c) : map (idName . cs_callee) path_calls
                   []    -> []
             in UnknownTotality (NoDecrease names)

    -- Report the cycle of a 'NoDecrease' reason from the node itself.
    startCycleReason n (NoDecrease ns@(_ : _))
      | (pre, post@(_ : _)) <- break (== n) (init ns) = NoDecrease (post ++ pre ++ [n])
    startCycleReason _ r = r

-- | Walk the body of one node. See Note [Totality of desugared Core].
walkNode
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFunSummary
  -> NameEnv (Id, NodeShape)
  -> NodeDef
  -> WalkOut
walkNode ctx status_env dfun_summaries top_shapes def =
  walkNodeWithUsage ctx status_env dfun_summaries top_shapes Nothing def

-- | Walk the body of one node, optionally checking the top expression as a
-- dictionary argument against a specific 'DictUsage'.
walkNodeWithUsage
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFunSummary
  -> NameEnv (Id, NodeShape)
  -> Maybe DictUsage
  -> NodeDef
  -> WalkOut
walkNodeWithUsage ctx status_env dfun_summaries top_shapes mb_usage def = case mb_usage of
  Just usage -> walkDictArg (nd_env def) usage (nd_body def)
  Nothing    -> walkExpr (nd_env def) (nd_body def)
  where
    this_mod = cc_this_mod ctx
    non_pos  = cc_non_pos ctx

    walkExpr :: WalkEnv -> CoreExpr -> WalkOut
    walkExpr env expr = case expr of
      Var v -> walkHead env False v []
      Lit _ -> mempty
      App {} -> case collectArgs expr of
        (f, args)
          | (head_cos, Var v) <- peelHead f ->
              foldMap castOut head_cos `andOut` walkHead env (not (null head_cos)) v args
          | (head_cos, Lam b inner) <- peelHead f, a : rest <- args ->
              -- Track immediate beta-redexes emitted by dependent foreach
              -- desugaring so subterm refinement flows to outer parameters.
              let (arg_out, env')
                    | isId b && isValArg a = (walkExpr env a, aliasTo env b a (forget [b] env))
                    | otherwise            = (mempty, forget [b] env)
              in foldMap castOut head_cos `andOut` arg_out `andOut` walkExpr env' (mkApps inner rest)
          | otherwise -> walkExpr env f `andOut` foldMap (walkExpr env) args
      Lam b body -> walkExpr (forget [b] env) body
      Let bind body -> walkLet env bind body
      Case scrut b _ alts ->
        walkExpr env scrut `andOut` foldMap (walkAlt env scrut b) alts
      Cast inner co -> castOut co `andOut` walkExpr env inner
      Tick _ inner -> walkExpr env inner
      Type _ -> mempty
      Coercion co -> castOut co
      Pack _ _ inner -> walkExpr env inner
      Unpack _ x pkg body ->
        walkExpr env pkg `andOut` walkExpr (aliasTo env x pkg (forget [x] env)) body

    castOut co =
      badCast co `andOut` assumedTrusted (cc_cast_assumed_trusted ctx co)

    hasUntrustedRule v =
      idName v `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v

    isStringLitExpr (Lit (LitString _)) = True
    isStringLitExpr (Tick _ e)          = isStringLitExpr e
    isStringLitExpr _                   = False

    isEvaluatedTypeErrorLit (Lit (LitString bs)) =
      BS8.unpack bs == "evaluated type expression"
    isEvaluatedTypeErrorLit (Tick _ e) = isEvaluatedTypeErrorLit e
    isEvaluatedTypeErrorLit _          = False

    isTrueId v =
      nameModule_maybe (idName v) == Just gHC_TYPES
      && occNameFS (getOccName (idName v)) == fsLit "isTrue#"

    isTotalComparisonExpr e = case collectArgs (stripTicks e) of
      (Var op_id, op_args)
        | Just op <- isPrimOpId_maybe op_id
        , isTotalPrimOp op
        , isComparisonPrimOp op
        , not (hasUntrustedRule op_id)
        , length (filter isValArg op_args) == 2
        -> True
      _ -> False
      where
        stripTicks (Tick _ inner) = stripTicks inner
        stripTicks other          = other

    walkHead :: WalkEnv -> Bool -> Id -> [CoreExpr] -> WalkOut
    walkHead env has_head_cast v args
      -- Certified type-valued functions compile their type-expression RHS to
      -- @typeError "evaluated type expression"#@. Tolerate that sentinel only
      -- inside a certified large elimination, never in value-level functions.
      | v `hasKey` typeErrorIdKey
      , we_allow_type_error env
      , [msg] <- val_args
      , isEvaluatedTypeErrorLit msg
      = mempty

      -- GHC.Internal.Types.isTrue# and tagToEnum# @Bool are total when
      -- applied directly to a pure total comparison primop (which returns
      -- only 0# or 1#). Arbitrary Int# arguments remain rejected.
      | isTrueId v
      , not (hasUntrustedRule v)
      , arg : rest <- val_args
      , isTotalComparisonExpr arg
      = walkExpr env arg `andOut` foldMap (walkExpr env) rest

      | Just TagToEnumOp <- isPrimOpId_maybe v
      , not (hasUntrustedRule v)
      , Type ty_arg : rest_args <- args
      , tyConAppTyCon_maybe (coreFullView ty_arg) == Just boolTyCon
      , arg : rest <- filter isValArg rest_args
      , isTotalComparisonExpr arg
      = walkExpr env arg `andOut` foldMap (walkExpr env) rest

      -- Division, remainder, unchecked shifts, and chr# are total when a
      -- literal argument satisfies the safety precondition of the primop.
      -- See Note [Total primitive operations].
      | Just op <- isPrimOpId_maybe v
      , not (hasUntrustedRule v)
      , isSafeLiteralPrimOpApp (cc_word_bits ctx) op val_args
      = foldMap (walkExpr env) args

      -- String-literal unpacking helpers are total only when applied to a
      -- static string literal and not rewritten by an untrusted rule.
      | any (v `hasKey`) literalKeys
      , not (hasUntrustedRule v)
      , addr : rest <- val_args
      , isStringLitExpr addr
      = foldMap (walkExpr env) rest

      -- Runtime calls from a value-level function to a type-valued function
      -- (large elimination) evaluate @typeError "evaluated type expression"#@.
      | not (we_allow_type_error env)
      , not (v `elemVarSet` we_bound env)
      , isLargeElim (idType v)
      = bad (CallsBottom (idName v)) `andOut` foldMap (walkExpr env) args

      -- Class selector applied to a dictionary: check only the selected field
      -- when the dictionary resolves to a checked DFun (local or imported).
      -- See Note [Totality of class instances and methods] and
      -- Note [Per-method dictionary totality footprints].
      | not has_head_cast
      , Just cls <- isClassOpId_maybe v
      , classKey cls /= withDictClassKey
      , not (hasUntrustedRule v)
      , Just sel_idx <- List.elemIndex v (classAllSelIds cls)
      , d : rest <- val_args
      = walkDictArg env (DictFields [(sel_idx, DictWhole)]) d
          `andOut` foldMap (walkExpr env) rest

      -- Imported default method with known dictionary selections applied to a
      -- local dictionary function: check the default method verdict and walk
      -- only the selected fields of the local dictionary function.
      -- See Note [Totality of class instances and methods].
      | isDefaultMethodOcc (getOccName (idName v))
      , isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just this_mod
      , not (hasUntrustedRule v)
      , TotalityDefault verdict (Just sel_idxs) <- cc_imported_totality ctx v
      , d : rest <- val_args
      , Just (ldf, dfun_args) <- resolveLocalDFunInWalk 16 env d
      , not (hasUntrustedRule (ldf_id ldf))
      , equalLength (ldf_bndrs ldf) dfun_args
      , let is_bad_co = isJust . castReason ctx
      , Just fields <- traverse (\i -> listToMaybe (drop i (ldf_fields ldf))
                                       >>= substCoreAndCheckCos is_bad_co
                                             (zip (ldf_bndrs ldf) dfun_args) (ldf_cos ldf))
                                sel_idxs
      = importedVerdictOut v verdict
          `andOut` foldMap (walkExpr env) dfun_args
          `andOut` foldMap (walkExpr env) fields
          `andOut` foldMap (walkExpr env) rest

      -- See Note [Parametric higher-order callback subterms] and
      -- Note [Callback subterms in interfaces].
      | isNothing (nodeShape env v)
      , Just comb_out <- verifiedTotalCombinatorOut env v
      , let arity = length val_args
      , Just plan <- refineCallbackPlan (parametricCallbackPlan non_pos (idType v) arity)
                                       (recordedCallbackPlan v arity)
      = let fp = callDictFootprint env has_head_cast v
        in comb_out `andOut` walkCallbackPlan env fp plan val_args

      | otherwise =
          let fp = callDictFootprint env has_head_cast v
          in headOut `andOut`
               if null fp
                 then foldMap (walkExpr env) args
                 else walkArgsWithFootprint env fp args
      where
        val_args = filter isValArg args
        headOut = case nodeShape env v of
          Just (node, shape)
            | length val_args >= ns_arity shape ->
                mempty { wo_calls = [ CallSite
                                        { cs_caller = we_self env
                                        , cs_callee = node
                                        , cs_pats   = we_pats env
                                        , cs_args   = map patArg (take (ns_prefix shape) (we_pats env))
                                                      ++ map (sizeArgOf env) (take (ns_arity shape) val_args) } ]
                       , wo_refs = [node] }
            | otherwise -> mempty { wo_refs = [node], wo_vals = [node] }
          Nothing -> idOut env v

    callDictFootprint :: WalkEnv -> Bool -> Id -> DictParamFootprint
    callDictFootprint env has_head_cast v
      | has_head_cast            = []
      | isJust (nodeShape env v) = []
      | hasUntrustedRule v       = []
      | Just fp <- lookupNameEnv (cc_dict_footprints ctx) (idName v)
      , Just st <- lookupNameEnv status_env (idName v)
      , isTotalOrAssumingStatus st = fp
      | isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just this_mod
      , not (cc_source_import ctx (idName v))
      , let info = cc_imported_totality ctx v
      , isTotalOrAssumingInfo info = totalityDictFootprint info
      | otherwise                = []

    walkArgsWithFootprint :: WalkEnv -> DictParamFootprint -> [CoreExpr] -> WalkOut
    walkArgsWithFootprint env fp = go 0
      where
        go _ [] = mempty
        go !i (a : as)
          | isValArg a = walkDictArg env (lookupDictUsage fp i) a `andOut` go (i + 1) as
          | otherwise  = walkExpr env a `andOut` go i as

    matchSuperSel :: CoreExpr -> Maybe (Int, CoreExpr)
    matchSuperSel e = case collectArgs (stripTicksOnly e) of
      (fun, args)
        | Var sel <- stripTicksOnly fun
        , Just cls <- isClassOpId_maybe sel
        , classKey cls /= withDictClassKey
        , not (hasUntrustedRule sel)
        , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
        , [inner_d] <- filter isValArg args
        -> Just (sel_idx, inner_d)
      _ -> Nothing

    -- Check a dictionary argument against its required 'DictUsage'.
    -- Falls back conservatively to 'walkExpr' whenever the expression does not
    -- resolve cleanly to a checked local or imported DFun.
    walkDictArg :: WalkEnv -> DictUsage -> CoreExpr -> WalkOut
    walkDictArg env DictWhole expr = walkExpr env expr
    walkDictArg env usage0 expr0   = go (16 :: Int) env usage0 expr0
      where
        go 0 e_env _ e = walkExpr e_env e
        go fuel e_env usage e = case collectArgs (stripTicksOnly e) of
          (fun, args)
            | Var x <- stripTicksOnly fun
            , Just rhs <- lookupDictExpr e_env x ->
                go (fuel - 1) (e_env { we_dict_exprs = delVarEnv (we_dict_exprs e_env) x })
                   usage (mkApps rhs args)
          _ | Just (sel_idx, inner_d) <- matchSuperSel e ->
                go (fuel - 1) e_env (nestPathUsage [sel_idx] usage) inner_d
            | Just (dfun, dfun_args, mb_local, own_v, fields) <- resolveTrackedDFun e ->
                checkDFunUsage e_env e dfun dfun_args mb_local own_v fields usage
            | otherwise -> walkExpr e_env e

    resolveTrackedDFun
      :: CoreExpr
      -> Maybe (Id, [CoreArg], Maybe LocalDFunSummary, TotalityVerdict, [DFunFieldTotality])
    resolveTrackedDFun expr = case collectArgs (stripTicksOnly expr) of
      (fun, args)
        | Var df <- stripTicksOnly fun
        , isDFunId df
        , Just (res_cls, _) <- getClassPredTys_maybe (exprType expr)
        , Just (df_cls, _)  <- getClassPredTys_maybe (dfunHead (idType df))
        , res_cls == df_cls ->
            case lookupNameEnv dfun_summaries (idName df) of
              Just lds
                | TotalityDFunInfo own_v fields <- lds_info lds ->
                    Just (df, args, Just lds, own_v, fields)
              _ | isExternalName (idName df)
                , nameModule_maybe (idName df) /= Just this_mod
                , not (cc_source_import ctx (idName df))
                , TotalityDFunInfo own_v fields <- cc_imported_totality ctx df ->
                    Just (df, args, Nothing, own_v, fields)
                | otherwise -> Nothing
      _ -> Nothing

    resolveTrackedDict :: Int -> WalkEnv -> CoreExpr -> Bool
    resolveTrackedDict 0 _ _ = False
    resolveTrackedDict fuel env expr = case collectArgs (stripTicksOnly expr) of
      (fun, args)
        | Var x <- stripTicksOnly fun
        , Just rhs <- lookupDictExpr env x ->
            resolveTrackedDict (fuel - 1) (env { we_dict_exprs = delVarEnv (we_dict_exprs env) x }) (mkApps rhs args)
      _ | Just (_, inner_d) <- matchSuperSel expr ->
            resolveTrackedDict (fuel - 1) env inner_d
        | otherwise -> isJust (resolveTrackedDFun expr)

    checkDFunUsage
      :: WalkEnv
      -> CoreExpr
      -> Id
      -> [CoreArg]
      -> Maybe LocalDFunSummary
      -> TotalityVerdict
      -> [DFunFieldTotality]
      -> DictUsage
      -> WalkOut
    checkDFunUsage env orig_expr dfun dfun_args mb_local own_v fields usage
      | hasUntrustedRule dfun =
          if nameModule_maybe (idName dfun) == Just this_mod
            then bad (CallsNotTotal (idName dfun) RuleHead)
            else bad (CallsImported (idName dfun) ReasonRuleHead Nothing)
      | otherwise = case usage of
          DictWhole -> walkExpr env orig_expr
          DictFields reqs ->
            let val_args = filter isValArg dfun_args
                n_val    = length val_args
                own_out  = dfunVerdictOut dfun (mb_local >>= lds_own_reason) own_v
                init_req = IntMap.fromList [ (j, DictFields []) | j <- [0 .. n_val - 1] ]
            in case evalReqs True n_val fields reqs (own_out, init_req) of
                 Nothing -> walkExpr env orig_expr
                 Just (ver_out, slot_reqs) ->
                   ver_out `andOut` foldMap (walkOneDFunArg slot_reqs) (zip [0 :: Int ..] val_args)
      where
        walkOneDFunArg slot_reqs (j, arg_j) =
          walkDictArg env (IntMap.findWithDefault DictWhole j slot_reqs) arg_j

        evalReqs :: Bool
                 -> Int
                 -> [DFunFieldTotality]
                 -> [(Int, DictUsage)]
                 -> (WalkOut, IntMap.IntMap DictUsage)
                 -> Maybe (WalkOut, IntMap.IntMap DictUsage)
        evalReqs _ _ _ [] acc = Just acc
        evalReqs is_top n_val fs ((k, sub_u) : rest) acc = do
          fld <- listToMaybe (drop k fs)
          let local_r = if is_top
                          then mb_local >>= (\lds -> listToMaybe (drop k (lds_field_reasons lds))) >>= id
                          else Nothing
          acc' <- evalOneField n_val local_r fld sub_u acc
          evalReqs is_top n_val fs rest acc'

        evalOneField :: Int
                     -> Maybe TotalityReason
                     -> DFunFieldTotality
                     -> DictUsage
                     -> (WalkOut, IntMap.IntMap DictUsage)
                     -> Maybe (WalkOut, IntMap.IntMap DictUsage)
        evalOneField n_val local_r fld sub_u (v_acc, r_acc) = case fld of
          DFunField v fp ->
            let v_acc' = v_acc `andOut` dfunVerdictOut dfun local_r v
                r_acc' = mergeFpIntoReq n_val fp r_acc
            in Just (v_acc', r_acc')
          DFunSuperField v sub_fs fp -> case sub_u of
            DictWhole ->
              let v_acc' = v_acc `andOut` dfunVerdictOut dfun local_r v
                  r_acc' = mergeFpIntoReq n_val fp r_acc
              in Just (v_acc', r_acc')
            DictFields [] -> Just (v_acc, r_acc)
            DictFields sub_reqs -> evalReqs False n_val sub_fs sub_reqs (v_acc, r_acc)
          DFunParamField slot path
            | slot >= 0 && slot < n_val ->
                let r_acc' = IntMap.insertWith mergeDictUsage slot (nestPathUsage path sub_u) r_acc
                in Just (v_acc, r_acc')
            | otherwise -> Nothing

        mergeFpIntoReq n_val fp r_acc =
          foldl' (\m j -> IntMap.insertWith mergeDictUsage j (lookupDictUsage fp j) m)
                 r_acc [0 .. n_val - 1]

    dfunVerdictOut :: Id -> Maybe TotalityReason -> TotalityVerdict -> WalkOut
    dfunVerdictOut dfun mb_local_r verdict = case verdict of
      VerdictTotal p          -> provOut p
      VerdictTotalAssuming ta -> assumed (fillStrippedAssumptions (idName dfun) ta)
      VerdictTotalPendingBoot p ta bs ->
        provOut p `andOut` assumed (fillStrippedAssumptions (idName dfun) ta) `andOut` pendingBoot bs
      _ -> case mb_local_r of
             Just r  -> bad (CallsNotTotal (idName dfun) r)
             Nothing -> verdictOut (idName dfun) verdict

    verifiedTotalCombinatorOut :: WalkEnv -> Id -> Maybe WalkOut
    verifiedTotalCombinatorOut _ v
      | v `hasKey` patErrorIdKey
        || v `hasKey` typeErrorIdKey
        || v `hasKey` recConErrorIdKey
        || v `hasKey` recSelErrorIdKey
        || v `hasKey` unsafeEqualityProofIdKey
        || v `hasKey` unsafeCoercePrimIdKey = Nothing
      | hasUntrustedRule v = Nothing
      | isUncheckedDeadEndId v = Nothing
      | isJust (dataConOf v) || isFCallId v || isJust (isPrimOpId_maybe v) || isJust (isClassOpId_maybe v) = Nothing
      | isLargeElim (idType v) = Nothing
      | Just status <- lookupNameEnv status_env (idName v) = case status of
          Total p          -> Just (provOut p)
          TotalAssuming ta -> Just (assumed ta)
          _                -> Nothing
      | isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just this_mod
      , TotalityFun verdict <- cc_imported_totality ctx v = case verdict of
          VerdictTotal p          -> Just (provOut p)
          VerdictTotalAssuming ta -> Just (assumed (fillStrippedAssumptions (idName v) ta))
          _                       -> Nothing
      | otherwise = Nothing

    recordedCallbackPlan :: Id -> Int -> Maybe (Int, Int)
    recordedCallbackPlan v arity = do
      let name = idName v
      summary <- case lookupNameEnv status_env name of
        Just (Total CoreTotalityProv) -> cc_callback_summary ctx name
        Nothing | isExternalName name, nameModule_maybe name /= Just this_mod
                , not (cc_source_import ctx name)
                , let info = cc_imported_totality ctx v
                , TotalityFun (VerdictTotal CoreTotalityProv) <- info
                -> totalityCallbackSummary info
        _ -> Nothing
      if callbackProviderArity summary == arity
        then Just (callbackValueSlot summary, callbackRootSlot summary)
        else Nothing

    walkCallbackPlan :: WalkEnv -> DictParamFootprint -> CallbackPlan -> [CoreExpr] -> WalkOut
    walkCallbackPlan env fp plan val_args =
      foldMap walkOne (zip [0 :: Int ..] val_args)
      where
        evalSource (CbSrcStrict i) = ArgElemOf (sizeArgOf env (val_args !! i))
        evalSource (CbSrcWeak i)   = sizeArgOf env (val_args !! i)

        walkOne (i, arg) = case lookup i plan of
          Just raw_specs ->
            let slot_specs = map (fmap (map evalSource)) raw_specs
            in walkCallbackArg env slot_specs arg
          Nothing -> walkDictArg env (lookupDictUsage fp i) arg

    walkCallbackArg :: WalkEnv -> [Maybe [SizeArg]] -> CoreExpr -> WalkOut
    walkCallbackArg env slot_specs cb_expr =
      let (cb_cos, cb_tvs, core_cb) = peelCb cb_expr
          env0    = forget cb_tvs env
          cos_out = foldMap castOut cb_cos
      in case peelValLams (length slot_specs) core_cb of
           (val_bndrs@(_ : _), lam_body)
             | let (bound_specs, rem_specs) = splitAt (length val_bndrs) slot_specs
             , Just bound_combos <- combosOf bound_specs ->
                 cos_out `andOut` foldMap (walkLamCombo env0 val_bndrs bound_specs rem_specs lam_body) bound_combos
           ([], _)
             | (head_e, cb_args) <- collectArgs core_cb
             , (head_cos, Var f) <- peelHead head_e
             , Just (node, shape) <- nodeShape env0 f
             , let val_prefix = filter isValArg cb_args
             , length val_prefix + length slot_specs >= ns_arity shape
             , Just cb_combos <- combosOf slot_specs ->
                 cos_out
                   `andOut` foldMap castOut head_cos
                   `andOut` foldMap (walkExpr env0) cb_args
                   `andOut` mempty
                     { wo_calls =
                         [ CallSite
                             { cs_caller = we_self env0
                             , cs_callee = node
                             , cs_pats   = we_pats env0
                             , cs_args   = map patArg (take (ns_prefix shape) (we_pats env0))
                                           ++ take (ns_arity shape)
                                                (map (sizeArgOf env0) val_prefix ++ assigned)
                             }
                         | assigned <- cb_combos
                         ]
                     , wo_refs = [node]
                     }
           _ -> walkExpr env cb_expr
      where
        maxCallbackCombos :: Int
        maxCallbackCombos = 16

        combosOf :: [Maybe [SizeArg]] -> Maybe [[SizeArg]]
        combosOf = go 1
          where
            go _ [] = Just [[]]
            go !n (ms : rest) =
              let choices = fromMaybe [ArgOther] ms
                  k       = length choices
                  n'      = n * k
              in if k == 0 || n' > maxCallbackCombos
                   then Nothing
                   else do
                     rest_combos <- go n' rest
                     pure [ c : ts | c <- choices, ts <- rest_combos ]

        peelCb e = case e of
          Cast inner co           -> let (cs, tvs, h) = peelCb inner in (co : cs, tvs, h)
          Tick _ inner            -> peelCb inner
          Lam b inner | isTyVar b -> let (cs, tvs, h) = peelCb inner in (cs, b : tvs, h)
          _                       -> ([], [], e)

        peelValLams :: Int -> CoreExpr -> ([Id], CoreExpr)
        peelValLams 0 e = ([], e)
        peelValLams n (Lam b inner)
          | isId b = let (bs, bdy) = peelValLams (n - 1) inner in (b : bs, bdy)
        peelValLams _ e = ([], e)

        walkLamCombo env0 val_bndrs bound_specs rem_specs lam_body assigned =
          let env_f = forget val_bndrs env0
              sub_pairs =
                [ (b, sa)
                | (b, spec, sa) <- zip3 val_bndrs bound_specs assigned
                , isJust spec
                , not (isFunLikeType (cc_fam_envs ctx) (idType b))
                ]
              env1 = env_f { we_subterms = extendVarEnvList (we_subterms env_f) sub_pairs }
          in if null rem_specs
               then walkExpr env1 lam_body
               else walkCallbackArg env1 rem_specs lam_body

    nodeShape env v = case lookupVarEnv (we_nodes env) v of
      Just s  -> Just (v, s)
      Nothing -> lookupNameEnv top_shapes (idName v)

    idOut :: WalkEnv -> Id -> WalkOut
    idOut env v
      | v `hasKey` patErrorIdKey =
          if we_checked env then mempty else bad (CallsBottom name)
      | v `hasKey` typeErrorIdKey = bad DeferredTypeError
      | v `hasKey` recConErrorIdKey = bad MissingRecordField
      | v `hasKey` recSelErrorIdKey = bad (PartialSelector (idName (we_self env)))
      | v `hasKey` unsafeEqualityProofIdKey || v `hasKey` unsafeCoercePrimIdKey = bad (UnsafeId name)
      | isExternalName name
      , hasUntrustedRule v =
          if nameModule_maybe name == Just this_mod
            then bad (CallsNotTotal name RuleHead)
            else bad (CallsImported name ReasonRuleHead Nothing)
      -- See Note [Totality of Unsatisfiable].
      | v `hasKey` unsatisfiableIdKey = mempty
      | isUncheckedDeadEndId v = bad (CallsBottom name)
      | Just dc <- dataConOf v =
          let tc = dataConTyCon dc
          in if non_pos tc
               then bad (NonPositiveType (tyConName tc))
               else assumedTrusted (cc_assumed_trusted_deps ctx tc)
      | isFCallId v = bad (ForeignCall name)
      | Just op <- isPrimOpId_maybe v =
          if isTotalPrimOp op then mempty else bad (UnsafePrimOp name)
      | Just cls <- isClassOpId_maybe v =
          if classKey cls == withDictClassKey then bad (UnsafeId name) else mempty
      | Just dict_rhs <- lookupVarEnv (we_dict_exprs env) v =
          walkExpr (env { we_dict_exprs = delVarEnv (we_dict_exprs env) v }) dict_rhs
      | Just status <- lookupNameEnv status_env name =
          localStatusOut v status
      | not (isExternalName name) =
          if v `elemVarSet` we_bound env || isEqualityEvidence (idType v)
            then mempty
            else bad (UsesInstance (idType v))
      | nameModule_maybe name == Just this_mod =
          bad (CallsUnclassified name)
      | otherwise = importedOut v
      where
        name = idName v

    localStatusOut v status = case status of
      Total p          -> provOut p
      TotalAssuming ta -> assumed ta
      TotalPendingBoot p ta bs -> provOut p `andOut` assumed ta `andOut` pendingBoot bs
      _ | Just r <- statusReason status ->
        if not (isExternalName (idName v)) && isDictTy (idType v)
          then case r of
            UsesInstance {}   -> bad r
            CallsNotTotal {}  -> bad r
            CallsImported {}  -> bad r
            CallsUnchecked {} -> bad r
            _                 -> bad (UsesInstance (dfunHead (idType v)))
          else bad (CallsNotTotal (idName v) r)
        | otherwise -> mempty

    verdictOut name verdict = case verdict of
      VerdictTotal p            -> provOut p
      VerdictTotalAssuming ta   -> assumed (fillStrippedAssumptions name ta)
      VerdictTotalPendingBoot p ta bs ->
        provOut p `andOut` assumed (fillStrippedAssumptions name ta) `andOut` pendingBoot bs
      VerdictNotTotal k c       -> bad (CallsImported name k c)
      VerdictUnknown k c        -> bad (CallsImported name k c)

    importedVerdictOut v verdict
      | idName v `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v =
          bad (CallsImported (idName v) ReasonRuleHead Nothing)
      | otherwise = verdictOut (idName v) verdict

    -- See Note [Totality of imported functions] and
    -- Note [Deferred boot-import totality verdicts].
    importedOut v
      | name `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v =
          bad (CallsImported name ReasonRuleHead Nothing)
      | otherwise = case cc_imported_totality ctx v of
          TotalityFun verdict       -> verdictOut name verdict
          TotalityDFunInfo own fs   -> verdictOut name own `andOut` foldMap (verdictOut name . dfunFieldWholeVerdict) fs
          TotalityDefault verdict _ -> verdictOut name verdict
          TotalityUnchecked
            | cc_source_import ctx name -> pendingBoot [name]
            | isDFunId v                -> bad (UsesInstance (dfunHead (idType v)))
            | otherwise                 -> bad (CallsUnchecked name)
      where
        name = idName v

    lookupDictExpr env x = case lookupVarEnv (we_dict_exprs env) x of
      Just e  -> Just e
      Nothing -> lookupVarEnv (cc_ev_env ctx) x

    -- Resolve a dictionary expression to a local dictionary function
    -- application during the walk, without stripping unsafe casts.
    resolveLocalDFunInWalk :: Int -> WalkEnv -> CoreExpr -> Maybe (LocalDFun, [CoreArg])
    resolveLocalDFunInWalk 0 _ _ = Nothing
    resolveLocalDFunInWalk fuel env expr = do
      inner <- stripSafeCasts (isJust . castReason ctx) expr
      case collectArgs inner of
        (Var df, args)
          | Just ldf <- lookupNameEnv (cc_local_dfuns ctx) (idName df)
          , not (hasUntrustedRule df)
          -> Just (ldf, args)
        (Var x, args)
          | Just rhs <- lookupDictExpr env x
          -> resolveLocalDFunInWalk (fuel - 1) env (mkApps rhs args)
        _ -> Nothing

    literalKeys =
      [ unpackCStringIdKey, unpackCStringUtf8IdKey, unpackCStringAppendIdKey
      , unpackCStringAppendUtf8IdKey, unpackCStringFoldrIdKey, unpackCStringFoldrUtf8IdKey
      , cstringLengthIdKey ]

    peelHead e = case e of
      Cast inner co -> let (inner_cos, h) = peelHead inner in (co : inner_cos, h)
      Tick _ inner  -> peelHead inner
      _             -> ([], e)

    walkLet :: WalkEnv -> Bind Id -> CoreExpr -> WalkOut
    walkLet env (NonRec b rhs) body
      -- Inline trivial identity wrappers @let b = rhs in b@ (including those
      -- emitted by AbsBinds for non-recursive polymorphic local helpers and
      -- dependent nested-match join points) instead of creating a node that
      -- immediately escapes as a bare value.
      | (body_cos, Var b') <- peelHead body
      , b == b' =
          foldMap castOut body_cos `andOut` walkExpr env rhs
      | isNodeRhs b rhs =
          let (shape, d) = localNode env env b rhs
              env' = env { we_nodes = extendVarEnv (we_nodes env) b shape }
          in mempty { wo_defs = [d] } `andOut` walkExpr (withNode (forget [b] env') (b, shape)) body
      | isDictTy (idType b)
      , resolveTrackedDict 16 env rhs
      , varOccursFreeIn b body =
          let env' = (aliasTo env b rhs (forget [b] env))
                       { we_dict_exprs = extendVarEnv (we_dict_exprs env) b rhs }
          in walkExpr env' body
      | otherwise = walkExpr env rhs `andOut` walkExpr (aliasTo env b rhs (forget [b] env)) body
    walkLet env (Rec [(b, rhs)]) body
      | not (b `elemVarSet` exprFreeVars rhs) =
          walkLet env (NonRec b rhs) body
    walkLet env (Rec pairs) body =
      let shapes = [ (b, NodeShape (length (we_pats env)) (ownArity b rhs)) | (b, rhs) <- pairs ]
          env'   = env { we_nodes = foldl' (\m (b, s) -> extendVarEnv m b s) (we_nodes env) shapes }
          defs   = [ snd (localNode env env' b rhs) | (b, rhs) <- pairs ]
      in mempty { wo_defs = defs } `andOut` walkExpr env' body

    withNode env (b, shape) = env { we_nodes = extendVarEnv (we_nodes env) b shape }

    isNodeRhs b rhs = isJoinId b || ownArity b rhs > 0
    ownArity _ rhs = let (_, bndrs, _) = splitNodeParams rhs in length (filter isId bndrs)

    -- A local node: its lifted parameters are the current parameters of the
    -- enclosing node, then its own. See Note [Totality of desugared Core].
    localNode :: WalkEnv -> WalkEnv -> Id -> CoreExpr -> (NodeShape, NodeDef)
    localNode outer scope b rhs =
      let (rhs_cos, bndrs, inner) = splitNodeParams rhs
          own   = filter isId bndrs
          shape = NodeShape (length (we_pats outer)) (length own)
          env   = (forget own scope)
                    { we_self = b
                    , we_pats = we_pats outer ++ map SizeVar own }
      in (shape, NodeDef { nd_var = b, nd_body = inner, nd_env = env
                         , nd_extra = map BadCast rhs_cos
                         , nd_extra_assumed = case concatMap (cc_cast_assumed_trusted ctx) rhs_cos of
                             [] -> emptyTotalityAssumptions
                             ns -> trustedAssumptions ns
                         , nd_asserted_by = nd_asserted_by def
                         , nd_trusted_by  = nd_trusted_by def })

    walkAlt :: WalkEnv -> CoreExpr -> Id -> Alt Id -> WalkOut
    walkAlt env scrut b (Alt con fields rhs) = posOut `andOut` walkExpr env2 rhs
      where
        -- Strip any trailing native-index alias CoVar from dependent DataAlts
        -- so constructor pattern arity matches constructor application arity
        -- in SCT and aligns with dataConRepArgTys.
        ordinary_fields = case con of
          DataAlt dc
            | Just (ordinary, cv) <- splitNativeIndexedDataAlt dc fields
            , isCoVar cv -> ordinary
            | isNativeIndexDataAlt dc fields
            , (ordinary, [cv]) <- splitAt (dataConRepArity dc) fields
            , isCoVar cv -> ordinary
          _ -> fields
        val_fields = filter isId ordinary_fields
        -- Omit equality-evidence fields from SCT patterns and known-constructor
        -- maps so rebuilt GADT nodes with fresh equality evidence still match.
        -- See Note [Equality-evidence fields in size-change patterns].
        size_fields = filter (not . isEqualityEvidence . idType) val_fields
        posOut = case con of
          DataAlt dc ->
            let tc = dataConTyCon dc
            in if non_pos tc
                 then bad (NonPositiveType (tyConName tc))
                 else assumedTrusted (cc_assumed_trusted_deps ctx tc)
          _ -> mempty
        env1 = aliasTo env b scrut (forget (b : fields) env)
        -- See Note [Higher-order structural subterms and Acc].
        env2 = case con of
          DataAlt dc ->
            let mb_root  = hoValRoot env scrut
                ho_fs    = hoRecFields (cc_fam_envs ctx) non_pos (cc_same_scc ctx) dc ordinary_fields
                ho_pairs = [ (f, fromMaybe f mb_root) | f <- ho_fs ]
                fo_pairs = case mb_root of
                  Just root ->
                    [ (x, root)
                    | x <- firstOrderRecFields (cc_fam_envs ctx) non_pos (cc_same_scc ctx) dc ordinary_fields
                    ]
                  Nothing -> []
                sub_pairs = case scrutVar env scrut >>= lookupVarEnv (we_subterms env) of
                  Just sa | not (non_pos (dataConTyCon dc)) ->
                    let fld_sa = if isNewTyCon (dataConTyCon dc) then sa else ArgElemOf sa
                    in [ (x, fld_sa)
                       | x <- size_fields
                       , not (isFunLikeType (cc_fam_envs ctx) (idType x))
                       ]
                  _ -> []
                env_ho = env1
                  { we_ho_funs  = extendVarEnvList (we_ho_funs env1) ho_pairs
                  , we_ho_vals  = extendVarEnvList (we_ho_vals env1) fo_pairs
                  , we_subterms = extendVarEnvList (we_subterms env1) sub_pairs
                  }
            in case scrutVar env scrut of
                 Just v  -> refine dc size_fields v env_ho
                 Nothing -> env_ho
          _ -> env1

    scrutVar env e = case stripCasts e of
      Var v -> Just (resolve env v)
      _     -> Nothing

    resolve env v = maybe v (resolve env) (lookupVarEnv (we_aliases env) v)

    -- Replace the pattern variable v by the constructor pattern of the
    -- alternative, and record v as a known constructor application.
    refine dc fields v env =
      env { we_pats  = map (replacePat v (SizeCon dc [] (map SizeVar fields))) (we_pats env)
          , we_known = extendVarEnv (we_known env) v (dc, fields) }

    replacePat v new pat = case pat of
      SizeVar u | u == v    -> new
                | otherwise -> pat
      SizeCon dc ts ps      -> SizeCon dc ts (map (replacePat v new) ps)

    aliasTo env_before b e env_after = case stripCasts e of
      Var v | v /= b -> env_after { we_aliases = extendVarEnv (we_aliases env_after) b (resolve env_before v) }
      _ | Just root <- hoPartialFunRoot env_before e b
        -> env_after { we_ho_funs = extendVarEnv (we_ho_funs env_after) b root }
      _ | Just root <- hoValRoot env_before e
        , not (isFunLikeType (cc_fam_envs ctx) (idType b))
        -> env_after { we_ho_vals = extendVarEnv (we_ho_vals env_after) b root }
      _ -> env_after

    forget vs env = env
      { we_bound      = extendVarSetList (we_bound env) vs
      , we_aliases    = delVarEnvList (we_aliases env) vs
      , we_dict_exprs = delVarEnvList (we_dict_exprs env) vs
      , we_known      = delVarEnvList (we_known env) vs
      , we_ho_funs    = delVarEnvList (we_ho_funs env) vs
      , we_ho_vals    = delVarEnvList (we_ho_vals env) vs
      , we_subterms   = delVarEnvList (we_subterms env) vs
      , we_nodes      = delVarEnvList (we_nodes env) vs }

    -- Look up a local higher-order recursive field (or partial application
    -- thereof). Never consults 'we_ho_vals'.
    -- See Note [Higher-order structural subterms and Acc].
    hoFunRoot env f
      | not (isExternalName (idName f))
      , isNothing (nodeShape env f)
      = lookupVarEnv (we_ho_funs env) (resolve env f)
      | otherwise = Nothing

    -- Originating field of a partial application of a 'we_ho_funs' variable
    -- whose bound result still has a function type.
    hoPartialFunRoot env e b = case collectArgs (stripCasts e) of
      (Var f, args)
        | not (null args)
        , Just root <- hoFunRoot env f
        , not (any isValArg args) || isFunLikeType (cc_fam_envs ctx) (idType b)
        -> Just root
      _ -> Nothing

    -- Originating field of an expression that evaluates to a non-function
    -- strict structural subterm value.
    hoValRoot env e = case collectArgs (stripCasts e) of
      (Var x, []) -> lookupVarEnv (we_ho_vals env) (resolve env x)
      (Var f, args)
        | any isValArg args
        , Just root <- hoFunRoot env f
        , not (isFunLikeType (cc_fam_envs ctx) (exprType e))
        -> Just root
      _ -> Nothing

    patArg (SizeVar v)        = ArgVar v
    patArg (SizeCon dc ts ps) = ArgCon dc ts (map patArg ps)

    -- The size of an argument, as far as a pattern can describe it.
    -- See Note [Equality-evidence fields in size-change patterns].
    sizeArgOf :: WalkEnv -> CoreExpr -> SizeArg
    sizeArgOf env e = case collectArgs (stripCasts e) of
      (Var f, args)
        | Just dc <- dataConOf f
        -> ArgCon dc [] (map (sizeArgOf env) (filter isSizeValArg args))
      (Var x, []) ->
        let x' = resolve env x
        in case lookupVarEnv (we_subterms env) x' of
             Just sa -> sa
             Nothing -> case lookupVarEnv (we_ho_vals env) x' of
               Just root -> ArgApp root
               Nothing   -> case lookupVarEnv (we_known env) x' of
                 Just (dc, fs) -> ArgCon dc [] (map (sizeArgOf env . Var) fs)
                 Nothing       -> ArgVar x'
      (Var f, args)
        | any isValArg args
        , Just root <- hoFunRoot env f
        , not (isFunLikeType (cc_fam_envs ctx) (exprType e))
        -> ArgApp root
      _ -> ArgOther

    isSizeValArg :: CoreExpr -> Bool
    isSizeValArg arg
      | not (isValArg arg) = False
      | Coercion _ <- arg  = False
      | otherwise          = not (isEqualityEvidence (exprType arg))

{- Note [Higher-order structural subterms and Acc]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A strictly positive inductive datatype can have function-typed recursive
fields, such as the accessibility predicate

  data Acc r x where
    Acc :: (forall y. r y x -> Acc r y) -> Acc r x

or infinitely branching trees (@data Inf = Leaf | Node (Nat -> Inf)@) or
W-types. When a match binds a field @f@ of constructor @C@ of datatype @T@,
applying @f@ to arguments yields a strict structural subterm of @C f@,
provided @f@'s declared field type in @C@ has at least one value arrow and
returns a datatype @T'@ in the same strictly positive inductive SCC as @T@
(Abel and Altenkirch, JFP 2002; Agda and Rocq guard conditions).

Soundness requires two separate environments with strict invariants:

  1. 'we_ho_funs' maps a local variable @g@ to its originating pattern-bound
     field @root@ only when @g@'s declared type satisfies 'isHoRecField' (or
     @g@ is a type-only or curried partial application of a variable already
     in 'we_ho_funs' whose result is still function-typed).
  2. 'we_ho_vals' maps a local variable @x@ to @root@ only when @x@ is a
     non-function inductive subterm value obtained either by fully applying a
     'we_ho_funs' variable to value arguments or by projecting a direct
     first-order same-SCC inductive field ('firstOrderRecFields') from a
     'we_ho_vals' scrutinee. 'hoFunRoot' never consults 'we_ho_vals'.

Both restrictions are necessary for soundness:

  * An unrelated polymorphic function field such as
    @data WrapId = WrapId (forall a. a -> a)@ fails 'isHoRecField', so
    @badWrapId w@(WrapId f) = badWrapId (f w)@ is rejected.
  * When matching a subterm value @case f Zero of MkSneaky idFun g -> ...@ on
    @data Sneaky = Leaf | MkSneaky (forall a. a -> a) (Nat -> Sneaky)@, only
    @g@ satisfies 'isHoRecField' (so @g -> f@ enters 'we_ho_funs'), while
    @idFun@ satisfies neither 'isHoRecField' nor 'isFirstOrderRecField' and
    enters neither map. Thus @loop (idFun s)@ is rejected, whereas genuine
    multi-step @Acc@ peeling (@case f y lt of Acc g -> go y2 (g y2 lt2)@) and
    curried applications (@let h = f y in go y (h lt)@) remain accepted.
  * Requiring 'any isValArg args' and @not (isFunLikeType (exprType e))@
    ensures that a type-only or partial application of @f@ stays in
    'we_ho_funs' and is never treated as a saturated subterm value.
-}

-- | Align ordinary constructor alternative binders with 'dataConRepArgTys',
-- stripping leading existential type and coercion variables
-- ('dataConExTyCoVars'). Return empty for constructors with late evidence
-- ('dataConHasLateEvidence').
repAltFields :: DataCon -> [Var] -> [(Id, Type)]
repAltFields dc ordinary_fields
  | dataConHasLateEvidence dc = []
  | let rep_fields = drop (length (dataConExTyCoVars dc)) ordinary_fields
        rep_tys    = map scaledThing (dataConRepArgTys dc)
  , rep_fields `equalLength` rep_tys
  , all isId rep_fields
  = zip rep_fields rep_tys
  | otherwise = []

-- | Pattern-bound fields of @dc@ whose declared type is a strictly positive
-- recursive higher-order field (for example @f@ in @Acc f@ or @Node f@).
-- See Note [Higher-order structural subterms and Acc].
hoRecFields :: FamInstEnvs -> (TyCon -> Bool) -> (TyCon -> TyCon -> Bool) -> DataCon -> [Var] -> [Id]
hoRecFields fam_envs non_pos same_scc dc ordinary_fields
  | non_pos tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isHoRecField fam_envs same_scc tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Pattern-bound fields of @dc@ whose declared type is a direct first-order
-- occurrence of a datatype in the same strictly positive inductive SCC as
-- @dc@ (with no function arrows).
-- See Note [Higher-order structural subterms and Acc].
firstOrderRecFields :: FamInstEnvs -> (TyCon -> Bool) -> (TyCon -> TyCon -> Bool) -> DataCon -> [Var] -> [Id]
firstOrderRecFields fam_envs non_pos same_scc dc ordinary_fields
  | non_pos tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isFirstOrderRecField fam_envs same_scc tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Does @ty@ take at least one value argument and return a datatype in the
-- same strictly positive inductive SCC as @tc@?
isHoRecField :: FamInstEnvs -> (TyCon -> TyCon -> Bool) -> TyCon -> Type -> Bool
isHoRecField fam_envs same_scc tc = go False False
  where
    go normed seen_arrow ty = case coreFullView ty of
      FunTy _ _ _ _ res  -> go normed True res
      DepFunTy _ _ res   -> go normed True res
      ForAllTy _ _ res   -> go normed seen_arrow res
      DepDictTy _ res    -> go normed seen_arrow res
      CastTy inner _     -> go normed seen_arrow inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True seen_arrow (normaliseField fam_envs ty)
      TyConApp res_tc _
        | not normed, isFamilyTyCon res_tc
        -> go True seen_arrow (normaliseField fam_envs ty)
        | otherwise
        -> seen_arrow && same_scc tc res_tc
      _                  -> False

-- | Does @ty@ directly name a datatype in the same strictly positive inductive
-- SCC as @tc@ with no function arrows?
isFirstOrderRecField :: FamInstEnvs -> (TyCon -> TyCon -> Bool) -> TyCon -> Type -> Bool
isFirstOrderRecField fam_envs same_scc tc = go False
  where
    go normed ty = case coreFullView ty of
      CastTy inner _    -> go normed inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True (normaliseField fam_envs ty)
      TyConApp res_tc _
        | not normed, isFamilyTyCon res_tc
        -> go True (normaliseField fam_envs ty)
        | otherwise
        -> same_scc tc res_tc
      _                 -> False

-- | Does @ty@ still expect at least one value argument (after stripping
-- outer erased quantifiers, dictionary binders, and casts)?
isFunLikeType :: FamInstEnvs -> Type -> Bool
isFunLikeType fam_envs = go False
  where
    go normed ty = case coreFullView ty of
      FunTy {}         -> True
      DepFunTy {}      -> True
      ForAllTy _ _ res -> go normed res
      DepDictTy _ res  -> go normed res
      CastTy inner _   -> go normed inner
      app@(AppTy {})
        | not normed
        , Just hd <- tyConAppTyCon_maybe (coreFullView (fst (splitAppTys app)))
        , isFamilyTyCon hd
        -> go True (normaliseField fam_envs ty)
      TyConApp tc _
        | not normed, isFamilyTyCon tc
        -> go True (normaliseField fam_envs ty)
      _                -> False

-- | Is @res_tc@ in the same strictly positive inductive SCC as @tc@?
-- Uses the shared lazy SCC map from 'computeDatatypeSccs'.
sameInductiveScc :: FamReachCache -> FamInstEnvs -> (TyCon -> Bool)
                 -> NameEnv ([TyCon], NameSet) -> TyCon -> TyCon -> Bool
sameInductiveScc fam_cache fam_envs non_pos scc_env tc res_tc
  | res_tc == tc = True
  | isAlgDataTyCon res_tc
  , not (non_pos res_tc)
  , sameUnit tc res_tc
  = tyConName res_tc `elemNameSet` sccNamesOf tc
  | otherwise = False
  where
    sameUnit t t' =
      fmap moduleUnit (nameModule_maybe (tyConName t))
        == fmap moduleUnit (nameModule_maybe (tyConName t'))
    sccNamesOf t = case lookupNameEnv scc_env (tyConName t) of
      Just (_, names) -> names
      Nothing ->
        maybe (unitNameSet (tyConName t)) snd
              (lookupNameEnv (computeDatatypeSccs fam_cache fam_envs [t]) (tyConName t))

{- Note [Callback subterms in interfaces]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A total higher-order function can invoke its callback with a smaller input,
with its original input, or with a value that the callback returned. Its
totality verdict alone does not distinguish these cases.

The provider can establish one additional fact from its desugared body:
every invocation of a particular unary callback supplies a proper
constructor subterm of a particular input. Record the two value-argument
positions and the provider arity. Use the same positions as the size-change
call graph, including dictionary and coercion arguments. The ordinary
totality check must independently establish an unconditional built-in
verdict before the fact can be used or exported.

For a local provider, check the verdict from an already classified SCC.
For an imported provider, read its recorded verdict and callback summary.
The usual rule-head eligibility and saturation checks still apply. The plan
adds a bound on the callback argument; the size-change graph still has to
relate the provider's actual input to the caller's parameters. For example,
calling a scanner on a newly built singleton does not establish a decrease
from its element. See Note [Parametric higher-order callback subterms].

A combinator of type @(a -> Bool) -> a -> [a] -> Bool@ can take the
callback argument from either of its last two inputs. If the body only
uses list elements, keep that single source for the callback. Otherwise
the unused scalar input can add a non-decreasing edge. Preserve any
independently inferred bounds on the other callbacks.
-}

{- Note [Parametric higher-order callback subterms]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Recursive functions frequently traverse recursive values through verified-total
higher-order combinators, such as @map@, @foldr@, @zipWith@, @bimap@, or an
indexed relation eliminator such as

  fieldStepUnique
    :: (forall l x r. red (lit l) x -> r)
    -> (forall x a b. red x a -> red x b -> a :~: b)
    -> FieldStep lit red ord xs ys
    -> FieldStep lit red ord xs zs
    -> ys :~: zs

Without callback analysis, passing an SCC member @f@ as a callback causes
'walkHead' to record @f@ in 'wo_vals', rejecting the SCC with
'EscapingRecursion'.

When a call @comb args@ applies a verified-total, rule-free, non-SCC binding
@comb@, parametricity bounds every value of a universally quantified type
variable @alpha@ that @comb@ can pass to a callback, provided all of the
following conditions hold:

  1. @alpha@ does not occur free in any class or equality constraint of @comb@,
     nor in the kind of any other outer type parameter of @comb@.
  2. Every value parameter of @comb@ that mentions @alpha@ is one of:
       * a bare @alpha u1 ... uk@ (with @alpha@ absent from @u1 ... uk@) or a
         parametric strictly-positive newtype over @alpha@ (supplying a weak
         bound 'CbSrcWeak', @<=@);
       * a strictly positive algebraic @data@ container (not a @newtype@)
         whose constructors keep @alpha@ strictly positive and absent from
         'dataConEqSpecPreds', constructor @theta@, existential kinds, and type
         families (supplying a strict bound 'CbSrcStrict', emitting 'ArgElemOf');
       * a callback function whose value arguments are either unrelated to
         @alpha@ or bare @alpha u1 ... uk@, whose constraints and return type
         do not mention @alpha@.
     Any other parameter mentioning @alpha@ (such as a producer @Int -> alpha@,
     an endomorphism @alpha -> alpha@, a callback returning @Maybe (F alpha)@,
     or a GADT equating @alpha ~ T@) disqualifies @alpha@.
  3. At least one @alpha@-supplying argument is present, and the remaining
     result type of @comb@ does not place @alpha@ in any contravariant or
     function-argument position (rejecting partial applications of @comb@ that
     still expect another @alpha@ input).

Under these conditions, every @alpha@ value supplied to a callback originates
either from a strict structural subterm of one of the 'CbSrcStrict' algebraic
data arguments ('ArgElemOf') or from one of the 'CbSrcWeak' arguments.
Because 'ArgElemOf' only certifies a strict decrease against patterns greater
than or equal to the container argument, newly constructed wrappers such as
@map f [n]@ do not produce a decrease against @n@.
-}

-- | A value argument of a parametric combinator that supplies elements of a
-- universally quantified type variable.
-- See Note [Parametric higher-order callback subterms].
data ParamSource
  = CbSrcStrict !Int
    -- ^ Strictly positive algebraic data container at value-argument index (@<@).
  | CbSrcWeak !Int
    -- ^ Bare @alpha@ or parametric newtype at value-argument index (@<=@).

-- | Map from callback value-argument index to per-parameter source lists.
-- 'Just srcs' constrains a callback parameter to originate from @srcs@;
-- 'Nothing' marks a callback parameter unrelated to any tracked type variable.
type CallbackPlan = [(Int, [Maybe [ParamSource]])]

-- | Use a verified body bound to refine a unary callback's existing bounds.
-- Keep bounds for other callbacks and any bound with no matching root.
refineCallbackPlan :: Maybe CallbackPlan -> Maybe (Int, Int) -> Maybe CallbackPlan
refineCallbackPlan inferred Nothing = inferred
refineCallbackPlan inferred (Just (slot, root)) = Just (refine (fromMaybe [] inferred))
  where
    precise = (slot, [Just [CbSrcStrict root]])

    refine [] = [precise]
    refine (entry@(slot', specs) : rest)
      | slot' /= slot = entry : refine rest
      | [Nothing] <- specs = precise : rest
      | [Just sources] <- specs, any sameRoot sources = precise : rest
      | otherwise = entry : rest

    sameRoot (CbSrcStrict i) = i == root
    sameRoot (CbSrcWeak i)   = i == root

-- | Role of one value parameter of a combinator with respect to a candidate
-- universally quantified type variable @alpha@.
data ParamAlphaRole
  = ParamUnrelated
  | ParamBareAlpha
  | ParamStrictContainer
  | ParamCallback ![Bool]
  | ParamUnsupported

-- | Compute parametric callback subterm bounds for a saturated or partially
-- applied call to a verified-total combinator with @n_val_args@ value arguments.
-- Returns 'Nothing' when no callback parameter receives parametric bounds.
-- See Note [Parametric higher-order callback subterms].
parametricCallbackPlan :: (TyCon -> Bool) -> Type -> Int -> Maybe CallbackPlan
parametricCallbackPlan non_pos comb_ty n_val_args
  | n_val_args <= 0 = Nothing
  | null merged     = Nothing
  | otherwise       = Just merged
  where
    (outer_tvs, outer_preds, val_params, res_ty) = peelCombType n_val_args comb_ty

    merged = foldl' mergePlan [] (mapMaybe planForAlpha outer_tvs)

    planForAlpha :: TyVar -> Maybe CallbackPlan
    planForAlpha alpha
      | any (\p -> not (disjointVS alpha_set (tyCoVarsOfType p))) outer_preds = Nothing
      | any (\tv -> tv /= alpha && not (disjointVS alpha_set (tyCoVarsOfType (tyVarKind tv)))) outer_tvs = Nothing
      | not (safeResultType non_pos alpha_set res_ty) = Nothing
      | otherwise =
          let classified = [ (idx, classifyParam non_pos alpha ty) | (idx, ty) <- val_params ]
          in if any (isUnsupported . snd) classified
               then Nothing
               else
                 let sources =
                       [ CbSrcStrict idx | (idx, ParamStrictContainer) <- classified ]
                       ++ [ CbSrcWeak idx | (idx, ParamBareAlpha) <- classified ]
                     callbacks =
                       [ (idx, [ if b then Just sources else Nothing | b <- mask ])
                       | (idx, ParamCallback mask) <- classified
                       ]
                 in if null sources || null callbacks
                      then Nothing
                      else Just callbacks
      where
        alpha_set = unitVarSet alpha
        isUnsupported ParamUnsupported = True
        isUnsupported _                = False

    mergePlan :: CallbackPlan -> CallbackPlan -> CallbackPlan
    mergePlan = foldl' insertOne
      where
        insertOne [] entry = [entry]
        insertOne ((k, slots) : rest) entry@(k', slots')
          | k == k', equalLength slots slots' =
              (k, zipWith mergeSlot slots slots') : rest
          | otherwise = (k, slots) : insertOne rest entry

        mergeSlot Nothing   y         = y
        mergeSlot x         Nothing   = x
        mergeSlot (Just xs) (Just ys) = Just (xs ++ ys)

-- | Peel up to @max_vals@ value binders (including invisible dictionaries and
-- coercions) from a combinator's polymorphic type.
peelCombType :: Int -> Type -> ([TyVar], [Type], [(Int, Type)], Type)
peelCombType max_vals = go 0 [] [] []
  where
    go !idx tvs preds params ty = case coreFullView ty of
      ForAllTy _ bndr res ->
        go idx (binderVar bndr : tvs) preds params res
      FunTy { ft_af = af, ft_arg = arg, ft_res = res }
        | idx < max_vals ->
            if isInvisibleFunArg af
              then go (idx + 1) tvs (arg : preds) params res
              else go (idx + 1) tvs preds ((idx, arg) : params) res
      DepFunTy _ bndr res
        | idx < max_vals ->
            go (idx + 1) tvs preds ((idx, varType bndr) : params) res
      DepDictTy d res
        | idx < max_vals ->
            go (idx + 1) tvs (varType d : preds) params res
      other -> (reverse tvs, reverse preds, reverse params, other)

-- | Check whether @alpha_set@ is safe in the remaining result type of a
-- combinator: no remaining arrows or contravariant positions may accept
-- @alpha_set@ inputs.
safeResultType :: (TyCon -> Bool) -> VarSet -> Type -> Bool
safeResultType non_pos alpha_set ty
  | disjointVS alpha_set (tyCoVarsOfType ty) = True
  | otherwise = case coreFullView ty of
      FunTy {}    -> False
      DepFunTy {} -> False
      DepDictTy {} -> False
      ForAllTy _ bndr res ->
        disjointVS alpha_set (tyCoVarsOfType (binderType bndr))
          && safeResultType non_pos (delVarSet alpha_set (binderVar bndr)) res
      _ -> checkParamFieldPos non_pos [] alpha_set ty

-- | Classify one value parameter of a combinator with respect to @alpha@.
classifyParam :: (TyCon -> Bool) -> TyVar -> Type -> ParamAlphaRole
classifyParam non_pos alpha ty0
  | disjointVS alpha_set (tyCoVarsOfType ty) = ParamUnrelated
  | isHeadInVarSet alpha_set ty              = ParamBareAlpha
  | Just mask <- classifyCallback alpha ty   = ParamCallback mask
  | TyConApp tc tc_args <- ty
  , isAlgDataTyCon tc
  , not (non_pos tc)
  , equalLength tc_args (tyConTyVars tc)
  , let sub_idxs =
          [ i
          | (i, a) <- zip [0 :: Int ..] tc_args
          , not (disjointVS alpha_set (tyCoVarsOfType a))
          ]
  , not (null sub_idxs)
  , checkTyConParametric non_pos [] tc sub_idxs
  , all (\i -> checkParamFieldPos non_pos [] alpha_set (tc_args !! i)) sub_idxs
  = if isNewTyCon tc then ParamBareAlpha else ParamStrictContainer
  | otherwise = ParamUnsupported
  where
    alpha_set = unitVarSet alpha
    ty        = coreFullView ty0

-- | Recognise a callback function type whose value arguments are either
-- unrelated to @alpha@ or bare @alpha u1 ... uk@, and whose constraints and
-- return type do not mention @alpha@.
classifyCallback :: TyVar -> Type -> Maybe [Bool]
classifyCallback alpha = go False []
  where
    alpha_set = unitVarSet alpha
    go seen_arg acc ty = case coreFullView ty of
      ForAllTy _ bndr res
        | disjointVS alpha_set (tyCoVarsOfType (binderType bndr))
        , binderVar bndr /= alpha ->
            go seen_arg acc res
      FunTy { ft_af = af, ft_arg = arg, ft_res = res }
        | isInvisibleFunArg af ->
            if disjointVS alpha_set (tyCoVarsOfType arg)
              then go True (False : acc) res
              else Nothing
        | disjointVS alpha_set (tyCoVarsOfType arg) ->
            go True (False : acc) res
        | isHeadInVarSet alpha_set arg ->
            go True (True : acc) res
        | otherwise -> Nothing
      DepFunTy _ bndr res
        | let arg = varType bndr
        , disjointVS alpha_set (tyCoVarsOfType arg) ->
            go True (False : acc) res
        | isHeadInVarSet alpha_set (varType bndr) ->
            go True (True : acc) res
        | otherwise -> Nothing
      DepDictTy d res
        | disjointVS alpha_set (tyCoVarsOfType (varType d)) ->
            go True (False : acc) res
        | otherwise -> Nothing
      res
        | seen_arg
        , disjointVS alpha_set (tyCoVarsOfType res)
        , let mask = reverse acc
        , or mask ->
            Just mask
        | otherwise -> Nothing

-- | Check whether @ty@ is @tv u1 ... uk@ for some @tv@ in @tvs@, with @tvs@
-- absent from every argument @u1 ... uk@.
isHeadInVarSet :: VarSet -> Type -> Bool
isHeadInVarSet tvs ty = case coreFullView ty of
  TyVarTy tv   -> tv `elemVarSet` tvs
  AppTy fn arg -> disjointVS tvs (tyCoVarsOfType arg) && isHeadInVarSet tvs fn
  _            -> False

-- | Check whether algebraic datatype @tc@ is purely parametric and strictly
-- positive in the parameter positions @idxs@ across all of its constructors
-- (absent from GADT equalities, constructor theta, existential kinds, type
-- families, and negative arrow positions).
checkTyConParametric :: (TyCon -> Bool) -> [(Name, [Int])] -> TyCon -> [Int] -> Bool
checkTyConParametric non_pos visited tc idxs
  | not (isAlgDataTyCon tc) || non_pos tc = False
  | key `elem` visited                    = True
  | otherwise = all checkCon (tyConDataCons tc)
  where
    key     = (tyConName tc, idxs)
    visited' = key : visited
    tc_tvs  = tyConTyVars tc

    checkCon dc =
      let (univ_tvs, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
          dc_pos_tvs = mkVarSet [ tv | (i, tv) <- zip [0 :: Int ..] univ_tvs, i `elem` idxs ]
          eq_ok =
            all (\eq -> let (tv, rhs) = eqSpecPair eq
                        in not (tv `elemVarSet` dc_pos_tvs)
                           && disjointVS dc_pos_tvs (tyCoVarsOfType rhs)) eq_spec
            && all (\p -> disjointVS dc_pos_tvs (tyCoVarsOfType p)) (dataConEqSpecPreds dc)
          theta_ok = all (\p -> disjointVS dc_pos_tvs (tyCoVarsOfType p)) theta
          ex_ok    = all (\tv -> disjointVS dc_pos_tvs (tyCoVarsOfType (tyVarKind tv))) ex_tvs
      in equalLength univ_tvs tc_tvs
         && eq_ok && theta_ok && ex_ok
         && all (checkParamFieldPos non_pos visited' dc_pos_tvs . scaledThing) orig_args

-- | Check that every occurrence of @pos_tvs@ inside @ty@ is strictly positive
-- and purely parametric (never under a type family, cast, or left of an arrow).
checkParamFieldPos :: (TyCon -> Bool) -> [(Name, [Int])] -> VarSet -> Type -> Bool
checkParamFieldPos non_pos visited pos_tvs ty0
  | disjointVS pos_tvs (tyCoVarsOfType ty) = True
  | otherwise = case ty of
      TyVarTy tv -> tv `elemVarSet` pos_tvs
      AppTy fn arg ->
        disjointVS pos_tvs (tyCoVarsOfType arg) && isHeadInVarSet pos_tvs fn
      FunTy { ft_arg = arg, ft_res = res } ->
        disjointVS pos_tvs (tyCoVarsOfType arg)
          && checkParamFieldPos non_pos visited pos_tvs res
      DepFunTy _ bndr res ->
        disjointVS pos_tvs (tyCoVarsOfType (varType bndr))
          && checkParamFieldPos non_pos visited pos_tvs res
      ForAllTy _ bndr res ->
        disjointVS pos_tvs (tyCoVarsOfType (binderType bndr))
          && checkParamFieldPos non_pos visited (delVarSet pos_tvs (binderVar bndr)) res
      DepDictTy d res ->
        disjointVS pos_tvs (tyCoVarsOfType (varType d))
          && checkParamFieldPos non_pos visited pos_tvs res
      TyConApp tc args
        | isAlgDataTyCon tc
        , not (non_pos tc)
        , equalLength args (tyConTyVars tc)
        , let sub_idxs =
                [ i
                | (i, a) <- zip [0 :: Int ..] args
                , not (disjointVS pos_tvs (tyCoVarsOfType a))
                ] ->
            checkTyConParametric non_pos visited tc sub_idxs
              && all (\i -> checkParamFieldPos non_pos visited pos_tvs (args !! i)) sub_idxs
      _ -> False
  where
    ty = coreFullView ty0

disjointVS :: VarSet -> VarSet -> Bool
disjointVS a b = isEmptyVarSet (intersectVarSet a b)

{- Note [Equality-evidence fields in size-change patterns]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A GADT constructor can carry unlifted equality fields (@a ~# b@, @a ~R# b@)
or boxed equality-class fields (@a ~ b@, @a ~~ b@, @Coercible a b@). When a
recursive function matches a GADT node and rebuilds it at a new index with
fresh equality evidence, the pattern binds the old evidence while the call
constructs new evidence (such as @Eq# co@ or @Coercion co@).

Both 'walkAlt' (when calling 'refine') and 'sizeArgOf' omit equality-evidence
fields from 'SizeCon', 'we_known', and 'ArgCon'.

Soundness:
  * Equality evidence carries only an erased coercion and has no recursive
    value subterms. It adds a constant size to every node of that constructor,
    so omitting it preserves the structural order of 'sizeRel'.
  * Omitting an equality field never turns an equal node into a strictly
    smaller one: a rebuilt node still requires all remaining fields to relate
    and at least one argument to decrease strictly.
  * 'walkExpr' still walks all constructor arguments, including equality
    evidence, so non-total or unsafe evidence expressions remain rejected.
-}

{- Note [Peeling equality evidence from node parameters]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
When a function carries an equality constraint such as @(a ~ Bool) => Tree -> a@,
the desugarer emits an equality-evidence @let@ and a @case@ on @eq_sel $d~@
before the lambda that binds the remaining value parameters:

  \ @a ($d~ :: a ~ Bool) ->
    let $d~1 = Eq# ... in
    case eq_sel $d~ of co { __DEFAULT ->
    \ (ds :: Tree) -> ... }

'splitNodeRhs' stops at the @let@ or @case@, so size-change termination does
not see @ds@ as a node parameter and rejects structural recursion on @ds@.

'splitNodeParams' peels lambdas through casts, ticks, non-recursive equality
or dictionary @let@ bindings, and single-alternative @case@ expressions on
equality evidence, and wraps the peeled bindings back around the node body.
It peels a @let@ or @case@ wrapper only when at least one value lambda follows
it and no peeled lambda shadows a wrapper binder.

Soundness:
  * Every peeled @let@ right-hand side and @case@ scrutinee stays in the
    reconstructed node body, so 'walkNode' checks all of its obligations
    (bottom calls, unsafe casts, non-positive datatypes, and recursive calls).
  * Because the inner value parameters are not in scope in the peeled prefix
    and no earlier parameter has been scrutinised yet, a recursive call inside
    the prefix cannot pass a strict subterm of any parameter.
  * Equality evidence has no computational content beyond forcing the coercion
    dictionary, so floating the lambda across it preserves the call-argument
    relations that size-change termination checks.
-}

-- | The lambdas of a node, also under casts and ticks: the casts, the
-- binders and the body. A call of the node passes its arguments to the
-- lambdas.
splitNodeRhs :: CoreExpr -> ([Coercion], [Var], CoreExpr)
splitNodeRhs e = case e of
  Cast inner co -> let (cs, bs, body) = splitNodeRhs inner in (co : cs, bs, body)
  Tick _ inner  -> splitNodeRhs inner
  Lam b inner   -> let (cs, bs, body) = splitNodeRhs inner in (cs, b : bs, body)
  _             -> ([], [], e)

-- | Like 'splitNodeRhs', but also peels value lambdas across equality-evidence
-- @let@/@case@ wrappers and dictionary @let@ bindings, keeping the wrappers
-- in the returned body so all obligations remain checked.
-- See Note [Peeling equality evidence from node parameters].
splitNodeParams :: CoreExpr -> ([Coercion], [Var], CoreExpr)
splitNodeParams = go emptyVarSet
  where
    go !wb e = case e of
      Cast inner co ->
        let (cs, bs, body) = go wb inner
        in (co : cs, bs, body)
      Tick _ inner -> go wb inner
      Lam b inner
        | not (b `elemVarSet` wb) ->
            let (cs, bs, body) = go wb inner
            in (cs, b : bs, body)
      Let (NonRec d rhs) inner
        | isEqualityEvidence (idType d) || isDictTy (idType d)
        , let (cs, bs, body) = go (extendVarSet wb d) inner
        , any isNonCoVarId bs ->
            (cs, bs, Let (NonRec d rhs) body)
      Case scrut b ty [Alt con alt_bs inner]
        | isEqualityEvidence (exprType scrut)
        , isEqAlt con
        , let wb' = extendVarSetList wb (b : alt_bs)
        , let (cs, bs, body) = go wb' inner
        , any isNonCoVarId bs ->
            (cs, bs, Case scrut b ty [Alt con alt_bs body])
      _ -> ([], [], e)

    isEqAlt DEFAULT     = True
    isEqAlt (DataAlt _) = True
    isEqAlt (LitAlt _)  = False

{- Note [Total primitive operations]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
'isTotalPrimOp' is the explicit allowlist of primitive operations that are
always memory-safe, non-trapping, and terminating for every well-typed input.
'isSafeLiteralPrimOpApp' adds local rules for primitive operations that are
safe only when a literal argument satisfies a specific precondition:

  * Signed division and remainder (@quotInt#@, @remInt#@, @quotRemInt#@, and
    fixed-width signed forms): total when the divisor is a literal other than
    @0@ and @-1@. Division by @0@ traps, and signed @minBound / (-1)@ traps
    on overflow.
  * Unsigned single-word division and remainder (@quotWord#@, @remWord#@,
    @quotRemWord#@, and fixed-width unsigned forms): total when the divisor is
    a non-zero literal. @quotRemWord2#@ stays excluded because it traps unless
    the high word is smaller than the divisor.
  * Unchecked shifts (@uncheckedShiftL#@, @uncheckedIShiftRA#@, and siblings):
    total only when the shift count is a literal in @[0 .. width - 1]@ for the
    operand bit width (using the target platform word size for @Int#@ and
    @Word#@). Out-of-range shifts have undefined behaviour and produce poison
    on the LLVM backend, so variable or out-of-range shifts stay excluded.
  * @chr#@: total only when the argument is a literal in @[0 .. 0x10FFFF]@,
    matching the valid Unicode scalar range of 'Char#'. Arbitrary @Int#@
    arguments stay excluded.

Operations that remain excluded from 'isTotalPrimOp':
  * Operations that dereference or fabricate addresses (@addrToAny#@,
    @anyToAddr#@, @remAddr#@, @int2Addr#@) or forge tags (@tagToEnum#@, except
    the @Bool@ comparison rule in 'walkHead').
  * Mutable-reference and STM operations (@newMutVar#@, @readMutVar#@,
    @writeMutVar#@, @newTVar#@, @readTVar#@, @writeTVar#@): higher-order
    mutable cells encode Landin's knot (non-termination without syntactic
    recursion or non-positive datatypes), and @readTVar#@/@writeTVar#@ abort
    in the RTS if called outside @atomically#@.
-}

-- | Explicit allowlist of pure, memory-safe, non-trapping primitive operations.
-- See Note [Total primitive operations].
isTotalPrimOp :: PrimOp -> Bool
isTotalPrimOp op = case op of
  -- Char comparisons and ord#
  CharGtOp -> True; CharGeOp -> True; CharEqOp -> True; CharNeOp -> True
  CharLtOp -> True; CharLeOp -> True; OrdOp -> True
  -- Int8#
  Int8ToIntOp -> True; IntToInt8Op -> True; Int8NegOp -> True
  Int8AddOp -> True; Int8SubOp -> True; Int8MulOp -> True; Int8ToWord8Op -> True
  Int8EqOp -> True; Int8GeOp -> True; Int8GtOp -> True
  Int8LeOp -> True; Int8LtOp -> True; Int8NeOp -> True
  -- Word8#
  Word8ToWordOp -> True; WordToWord8Op -> True
  Word8AddOp -> True; Word8SubOp -> True; Word8MulOp -> True
  Word8AndOp -> True; Word8OrOp -> True; Word8XorOp -> True; Word8NotOp -> True
  Word8ToInt8Op -> True
  Word8EqOp -> True; Word8GeOp -> True; Word8GtOp -> True
  Word8LeOp -> True; Word8LtOp -> True; Word8NeOp -> True
  -- Int16#
  Int16ToIntOp -> True; IntToInt16Op -> True; Int16NegOp -> True
  Int16AddOp -> True; Int16SubOp -> True; Int16MulOp -> True; Int16ToWord16Op -> True
  Int16EqOp -> True; Int16GeOp -> True; Int16GtOp -> True
  Int16LeOp -> True; Int16LtOp -> True; Int16NeOp -> True
  -- Word16#
  Word16ToWordOp -> True; WordToWord16Op -> True
  Word16AddOp -> True; Word16SubOp -> True; Word16MulOp -> True
  Word16AndOp -> True; Word16OrOp -> True; Word16XorOp -> True; Word16NotOp -> True
  Word16ToInt16Op -> True
  Word16EqOp -> True; Word16GeOp -> True; Word16GtOp -> True
  Word16LeOp -> True; Word16LtOp -> True; Word16NeOp -> True
  -- Int32#
  Int32ToIntOp -> True; IntToInt32Op -> True; Int32NegOp -> True
  Int32AddOp -> True; Int32SubOp -> True; Int32MulOp -> True; Int32ToWord32Op -> True
  Int32EqOp -> True; Int32GeOp -> True; Int32GtOp -> True
  Int32LeOp -> True; Int32LtOp -> True; Int32NeOp -> True
  -- Word32#
  Word32ToWordOp -> True; WordToWord32Op -> True
  Word32AddOp -> True; Word32SubOp -> True; Word32MulOp -> True
  Word32AndOp -> True; Word32OrOp -> True; Word32XorOp -> True; Word32NotOp -> True
  Word32ToInt32Op -> True
  Word32EqOp -> True; Word32GeOp -> True; Word32GtOp -> True
  Word32LeOp -> True; Word32LtOp -> True; Word32NeOp -> True
  -- Int64#
  Int64ToIntOp -> True; IntToInt64Op -> True; Int64NegOp -> True
  Int64AddOp -> True; Int64SubOp -> True; Int64MulOp -> True; Int64ToWord64Op -> True
  Int64EqOp -> True; Int64GeOp -> True; Int64GtOp -> True
  Int64LeOp -> True; Int64LtOp -> True; Int64NeOp -> True
  -- Word64#
  Word64ToWordOp -> True; WordToWord64Op -> True
  Word64AddOp -> True; Word64SubOp -> True; Word64MulOp -> True
  Word64AndOp -> True; Word64OrOp -> True; Word64XorOp -> True; Word64NotOp -> True
  Word64ToInt64Op -> True
  Word64EqOp -> True; Word64GeOp -> True; Word64GtOp -> True
  Word64LeOp -> True; Word64LtOp -> True; Word64NeOp -> True
  -- Int#
  IntAddOp -> True; IntSubOp -> True; IntMulOp -> True
  IntMul2Op -> True; IntMulMayOfloOp -> True
  IntAndOp -> True; IntOrOp -> True; IntXorOp -> True; IntNotOp -> True
  IntNegOp -> True; IntAddCOp -> True; IntSubCOp -> True
  IntGtOp -> True; IntGeOp -> True; IntEqOp -> True; IntNeOp -> True
  IntLtOp -> True; IntLeOp -> True
  IntToWordOp -> True; IntToFloatOp -> True; IntToDoubleOp -> True
  -- Word#
  WordAddOp -> True; WordAddCOp -> True; WordSubCOp -> True; WordAdd2Op -> True
  WordSubOp -> True; WordMulOp -> True; WordMul2Op -> True
  WordAndOp -> True; WordOrOp -> True; WordXorOp -> True; WordNotOp -> True
  WordToIntOp -> True; WordToFloatOp -> True; WordToDoubleOp -> True
  WordGtOp -> True; WordGeOp -> True; WordEqOp -> True; WordNeOp -> True
  WordLtOp -> True; WordLeOp -> True
  PopCnt8Op -> True; PopCnt16Op -> True; PopCnt32Op -> True; PopCnt64Op -> True; PopCntOp -> True
  Clz8Op -> True; Clz16Op -> True; Clz32Op -> True; Clz64Op -> True; ClzOp -> True
  Ctz8Op -> True; Ctz16Op -> True; Ctz32Op -> True; Ctz64Op -> True; CtzOp -> True
  BSwap16Op -> True; BSwap32Op -> True; BSwap64Op -> True; BSwapOp -> True
  BRev8Op -> True; BRev16Op -> True; BRev32Op -> True; BRev64Op -> True; BRevOp -> True
  Narrow8IntOp -> True; Narrow16IntOp -> True; Narrow32IntOp -> True
  Narrow8WordOp -> True; Narrow16WordOp -> True; Narrow32WordOp -> True
  -- Float# and Double# (IEEE-754 operations do not trap)
  FloatGtOp -> True; FloatGeOp -> True; FloatEqOp -> True; FloatNeOp -> True
  FloatLtOp -> True; FloatLeOp -> True; FloatMinOp -> True; FloatMaxOp -> True
  FloatAddOp -> True; FloatSubOp -> True; FloatMulOp -> True; FloatDivOp -> True
  FloatNegOp -> True; FloatFabsOp -> True; FloatToDoubleOp -> True
  DoubleGtOp -> True; DoubleGeOp -> True; DoubleEqOp -> True; DoubleNeOp -> True
  DoubleLtOp -> True; DoubleLeOp -> True; DoubleMinOp -> True; DoubleMaxOp -> True
  DoubleAddOp -> True; DoubleSubOp -> True; DoubleMulOp -> True; DoubleDivOp -> True
  DoubleNegOp -> True; DoubleFabsOp -> True; DoubleToFloatOp -> True
  CastDoubleToWord64Op -> True; CastWord64ToDoubleOp -> True
  -- Tag inspection (never tagToEnum#)
  DataToTagSmallOp -> True; DataToTagLargeOp -> True
  -- Array length header reads (no indexing, cannot fail or diverge)
  SizeofArrayOp -> True; SizeofMutableArrayOp -> True
  SizeofSmallArrayOp -> True; SizeofSmallMutableArrayOp -> True
  GetSizeofSmallMutableArrayOp -> True
  SizeofByteArrayOp -> True; SizeofMutableByteArrayOp -> True
  GetSizeofMutableByteArrayOp -> True
  _ -> False

-- | Check whether a conditionally safe primitive operation is applied to a
-- literal argument that satisfies its safety precondition.
-- See Note [Total primitive operations].
isSafeLiteralPrimOpApp :: Int -> PrimOp -> [CoreExpr] -> Bool
isSafeLiteralPrimOpApp word_bits op val_args = case (op, val_args) of
  (ChrOp, [arg])
    | Just c <- litNumArg LitNumInt arg -> c >= 0 && c <= 0x10FFFF
  (_, [_, divisor])
    | Just (nt, is_signed) <- safeDivisorPrimOp op
    , Just d <- litNumArg nt divisor ->
        d /= 0 && (not is_signed || d /= (-1))
  (_, [_, shift_amt])
    | Just width <- safeShiftWidth word_bits op
    , Just n <- litNumArg LitNumInt shift_amt ->
        n >= 0 && n < fromIntegral width
  _ -> False
  where
    stripTicks (Tick _ inner) = stripTicks inner
    stripTicks other          = other

    litNumArg expected e = case stripTicks e of
      Lit (LitNumber nt n) | nt == expected -> Just n
      _                                     -> Nothing

    safeDivisorPrimOp p = case p of
      IntQuotOp       -> Just (LitNumInt, True)
      IntRemOp        -> Just (LitNumInt, True)
      IntQuotRemOp    -> Just (LitNumInt, True)
      Int8QuotOp      -> Just (LitNumInt8, True)
      Int8RemOp       -> Just (LitNumInt8, True)
      Int8QuotRemOp   -> Just (LitNumInt8, True)
      Int16QuotOp     -> Just (LitNumInt16, True)
      Int16RemOp      -> Just (LitNumInt16, True)
      Int16QuotRemOp  -> Just (LitNumInt16, True)
      Int32QuotOp     -> Just (LitNumInt32, True)
      Int32RemOp      -> Just (LitNumInt32, True)
      Int32QuotRemOp  -> Just (LitNumInt32, True)
      Int64QuotOp     -> Just (LitNumInt64, True)
      Int64RemOp      -> Just (LitNumInt64, True)
      WordQuotOp      -> Just (LitNumWord, False)
      WordRemOp       -> Just (LitNumWord, False)
      WordQuotRemOp   -> Just (LitNumWord, False)
      Word8QuotOp     -> Just (LitNumWord8, False)
      Word8RemOp      -> Just (LitNumWord8, False)
      Word8QuotRemOp  -> Just (LitNumWord8, False)
      Word16QuotOp    -> Just (LitNumWord16, False)
      Word16RemOp     -> Just (LitNumWord16, False)
      Word16QuotRemOp -> Just (LitNumWord16, False)
      Word32QuotOp    -> Just (LitNumWord32, False)
      Word32RemOp     -> Just (LitNumWord32, False)
      Word32QuotRemOp -> Just (LitNumWord32, False)
      Word64QuotOp    -> Just (LitNumWord64, False)
      Word64RemOp     -> Just (LitNumWord64, False)
      _               -> Nothing

    safeShiftWidth wb p = case p of
      Int8SllOp   -> Just 8;  Int8SraOp   -> Just 8;  Int8SrlOp   -> Just 8
      Word8SllOp  -> Just 8;  Word8SrlOp  -> Just 8
      Int16SllOp  -> Just 16; Int16SraOp  -> Just 16; Int16SrlOp  -> Just 16
      Word16SllOp -> Just 16; Word16SrlOp -> Just 16
      Int32SllOp  -> Just 32; Int32SraOp  -> Just 32; Int32SrlOp  -> Just 32
      Word32SllOp -> Just 32; Word32SrlOp -> Just 32
      Int64SllOp  -> Just 64; Int64SraOp  -> Just 64; Int64SrlOp  -> Just 64
      Word64SllOp -> Just 64; Word64SrlOp -> Just 64
      IntSllOp    -> Just wb; IntSraOp    -> Just wb; IntSrlOp    -> Just wb
      WordSllOp   -> Just wb; WordSrlOp   -> Just wb
      _           -> Nothing

{- Note [Memoised non-positive coercion reachability]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Checking a cast for non-positive datatypes ('mkCastReason') can run on
hundreds of coercions in a single dependent module. Each coercion often
mentions promoted source-table closed type families whose equations refer to
many other closed families.

Normalising every coercion endpoint and every reachable closed-family equation
for every cast is redundant when no non-positive datatype and no open type
family is reachable:

  1. Build a lazy per-module table @risky_memo@ mapping each 'TyCon' in the
     module universe to whether it is non-positive, an open family, a type
     synonym, or a closed family whose un-normalised transitive branch closure
     reaches a non-positive datatype or an open family.
  2. For each coercion endpoint (after synonym expansion) and for the coercion
     itself, check @risky_memo@ on its immediate 'TyCon's first. If none is
     risky, normalisation cannot introduce a non-positive datatype, so skip
     'normaliseField' completely.
  3. Only when an immediate 'TyCon' is risky (for example a closed family with
     one non-positive branch and one positive branch, or an open family) fall
     back to the exact normalised 'reachableTyCons' check.
-}

-- | Build a memoised check that reports the first non-positive 'TyCon'
-- reachable from a coercion (its left and right endpoint kinds after family
-- normalisation, plus every intermediate axiom and 'TyCon' inside the
-- coercion itself).
-- See Note [Memoised non-positive coercion reachability].
mkCastReason :: FamReachCache -> FamInstEnvs -> (TyCon -> Bool) -> [TyCon] -> Coercion -> Maybe TotalityReason
mkCastReason fam_cache fam_envs non_pos universe = checkCo
  where
    risky_memo = mkNameEnv [ (tyConName tc, computeRisky tc) | tc <- universe ]
    isRisky tc = fromMaybe (computeRisky tc) (lookupNameEnv risky_memo (tyConName tc))

    computeRisky tc
      | isAlgDataTyCon tc = non_pos tc
      | isOpenFamilyTyCon tc = True
      | isTypeSynonymTyCon tc = case synTyConRhs_maybe tc of
          Just rhs ->
            let rhs' = expandTypeSynonyms rhs
            in any computeRisky (nonDetEltsUniqSet (tyConsOfType rhs'))
          Nothing  -> True
      | isFamilyTyCon tc =
          any (\t -> non_pos t || isOpenFamilyTyCon t)
              (nonDetEltsUniqSet (fam_cache tc))
      | otherwise = False

    badInType ty =
      let raw0 = nonDetEltsUniqSet (tyConsOfType ty)
      in if not (any isRisky raw0)
           then Nothing
           else
             let ty' = expandTypeSynonyms ty
                 raw = nonDetEltsUniqSet (tyConsOfType ty')
             in if not (any isRisky raw)
                  then Nothing
                  else listToMaybe [ NonPositiveType (tyConName tc)
                                   | tc <- reachableTyConsWith fam_cache fam_envs ty', non_pos tc ]

    badInCo co =
      let raw = nonDetEltsUniqSet (tyConsOfType (CoercionTy co))
      in if not (any isRisky raw)
           then Nothing
           else listToMaybe [ NonPositiveType (tyConName tc)
                            | tc <- reachableFromTyConsWith fam_cache fam_envs raw, non_pos tc ]

    checkCo (Refl ty)          = badInType ty
    checkCo (GRefl _ ty MRefl) = badInType ty
    checkCo co =
      let Pair l r = coercionKind co
      in case badInType l of
           Just rsn -> Just rsn
           Nothing
             | l `eqType` r -> badInCo co
             | otherwise -> case badInType r of
                 Just rsn -> Just rsn
                 Nothing  -> badInCo co

-- | Collect @TRUSTED@-assumed datatype names reached through a coercion.
-- Uses a fast empty-universe check so modules without @TRUSTED@ datatypes
-- pay zero traversal cost. See Note [The TRUSTED pragma].
mkCastAssumedTrusted :: FamReachCache -> FamInstEnvs -> (TyCon -> [Name]) -> [TyCon] -> Coercion -> [Name]
mkCastAssumedTrusted fam_cache fam_envs assumed_deps universe
  | not (any (not . null . assumed_deps) universe) = const []
  | otherwise = checkCo
  where
    isRisky tc
      | not (null (assumed_deps tc)) = True
      | isFamilyTyCon tc =
          isOpenFamilyTyCon tc
            || any (not . null . assumed_deps) (nonDetEltsUniqSet (fam_cache tc))
      | otherwise = False

    inType ty =
      let ty' = expandTypeSynonyms ty
          raw = nonDetEltsUniqSet (tyConsOfType ty')
      in if not (any isRisky raw)
           then []
           else concatMap assumed_deps (reachableTyConsWith fam_cache fam_envs ty')

    inCo co =
      let raw = nonDetEltsUniqSet (tyConsOfType (CoercionTy co))
      in if not (any isRisky raw)
           then []
           else concatMap assumed_deps (reachableFromTyConsWith fam_cache fam_envs raw)

    checkCo (Refl ty)          = inType ty
    checkCo (GRefl _ ty MRefl) = inType ty
    checkCo co =
      let Pair l r = coercionKind co
          ns = inType l ++ (if l `eqType` r then [] else inType r) ++ inCo co
      in if null ns then [] else nubSortNames ns

-- | A cast through a non-positive datatype is a positivity obligation.
-- See Note [Totality of desugared Core] and
-- Note [Memoised non-positive coercion reachability].
castReason :: ClassifyCtx -> Coercion -> Maybe TotalityReason
castReason = cc_cast_reason

-- | The class constraint that a dictionary function gives.
dfunHead :: Type -> Type
dfunHead ty = case coreFullView ty of
  ForAllTy _ _ body                          -> dfunHead body
  FunTy { ft_af = af, ft_res = body }
    | isInvisibleFunArg af                   -> dfunHead body
  DepDictTy _ body                           -> dfunHead body
  _                                          -> ty

-- | Is this the type of equality evidence? Such evidence is a coercion, so
-- it is total.
isEqualityEvidence :: Type -> Bool
isEqualityEvidence ty = case classifyPredType ty of
  EqPred {}       -> True
  ClassPred cls _ -> isEqualityClass cls
  _               -> False

-- | Accumulate the 'TyCon's whose positivity a binding's Core can need into a
-- deduplicated set.
coreTyConsInto :: UniqSet TyCon -> CoreExpr -> UniqSet TyCon
coreTyConsInto !acc expr = case expr of
  Var v | Just dc <- isDataConWorkId_maybe v -> addOneToUniqSet acc (dataConTyCon dc)
        | Just dc <- isDataConWrapId_maybe v -> addOneToUniqSet acc (dataConTyCon dc)
        | otherwise -> acc
  Lit _ -> acc
  App f a -> coreTyConsInto (coreTyConsInto acc f) a
  Lam _ b -> coreTyConsInto acc b
  Let (NonRec _ r) b -> coreTyConsInto (coreTyConsInto acc r) b
  Let (Rec ps) b -> coreTyConsInto (foldl' (\a (_, r) -> coreTyConsInto a r) acc ps) b
  Case s _ _ alts ->
    foldl' (\a (Alt con _ r) -> coreTyConsInto (addAltTc a con) r) (coreTyConsInto acc s) alts
  Cast e co -> addCoTyCons (coreTyConsInto acc e) co
  Tick _ e -> coreTyConsInto acc e
  Type _ -> acc
  Coercion co -> addCoTyCons acc co
  Pack _ _ e -> coreTyConsInto acc e
  Unpack _ _ p b -> coreTyConsInto (coreTyConsInto acc p) b
  where
    addAltTc !a (DataAlt dc) = addOneToUniqSet a (dataConTyCon dc)
    addAltTc !a _            = a
    addCoTyCons !a (Refl ty)          = a `unionUniqSets` tyConsOfType ty
    addCoTyCons !a (GRefl _ ty MRefl) = a `unionUniqSets` tyConsOfType ty
    addCoTyCons !a co =
      let Pair l r = coercionKind co
      in a `unionUniqSets` tyConsOfTypes [l, r, CoercionTy co]

-- | Is @tc@ a concrete algebraic datatype (data or newtype) subject to
-- strict positivity checking?
isAlgDataTyCon :: TyCon -> Bool
isAlgDataTyCon tc =
  isAlgTyCon tc && not (isClassTyCon tc)
    && not (isAbstractTyCon tc) && not (isFamilyTyCon tc)

-- | Compute the mutually recursive algebraic datatype SCCs reachable within
-- the same unit from a seed list of 'TyCon's (covering both local and
-- same-unit imported datatypes, including @hs-boot@ cycles).
computeDatatypeSccs :: FamReachCache -> FamInstEnvs -> [TyCon] -> NameEnv ([TyCon], NameSet)
computeDatatypeSccs fam_cache fam_envs seeds = mkNameEnv
  [ (tyConName t, (ts, names))
  | scc <- stronglyConnCompFromEdgedVerticesUniq
             [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- refined_reached ]
  , let ts    = flattenSCC scc
        names = mkNameSet (map tyConName ts)
  , t <- ts
  ]
  where
    reached = go emptyNameSet (filter isAlgDataTyCon seeds)
    go _ [] = []
    go seen (t : ts)
      | tyConName t `elemNameSet` seen = go seen ts
      | otherwise =
          let next = fastNext t
          in (t, next) : go (extendNameSet seen (tyConName t)) (next ++ ts)

    -- First compute SCCs using the fast un-normalised closed-family closure.
    -- Only refine a multi-member SCC when one of its members has a family
    -- subterm or cast whose over-approximated closure hits another SCC member.
    coarse_sccs = stronglyConnCompFromEdgedVerticesUniq
      [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- reached ]
    needs_refine = mkNameEnv
      [ (tyConName t, scc_set)
      | CyclicSCC ts@(_ : _ : _) <- coarse_sccs
      , let scc_set = mkNameSet (map tyConName ts)
      , t <- ts
      , any (fieldNeedsRefine scc_set t) (conTys t)
      ]
    refined_reached
      | isEmptyNameEnv needs_refine = reached
      | otherwise =
          [ case lookupNameEnv needs_refine (tyConName t) of
              Just scc_set -> (t, refineNext scc_set t)
              Nothing      -> (t, next)
          | (t, next) <- reached
          ]

    sameUnit t t' =
      fmap moduleUnit (nameModule_maybe (tyConName t))
        == fmap moduleUnit (nameModule_maybe (tyConName t'))

    conTys t =
      [ ty
      | dc <- tyConDataCons t
      , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
      , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
      ]

    fastNext t =
      [ t'
      | t' <- nonDetEltsUniqSet $ unionManyUniqSets
                [ let ty' = expandTypeSynonyms ty
                      raw = nonDetEltsUniqSet (tyConsOfType ty')
                      fast = reachableFromTyConsSetWith fam_cache raw
                  in if any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                       then mkUniqSet (reachableTyConsWith fam_cache fam_envs ty')
                       else fast
                | ty <- conTys t
                ]
      , isAlgDataTyCon t'
      , sameUnit t t'
      ]

    fieldNeedsRefine scc_set t ty =
      let ty' = expandTypeSynonyms ty
      in any (\t' -> isAlgDataTyCon t' && t' /= t && tyConName t' `elemNameSet` scc_set)
             (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))

    refineNext scc_set t =
      [ t'
      | t' <- nonDetEltsUniqSet $ unionManyUniqSets
                [ let ty' = expandTypeSynonyms ty
                      raw = nonDetEltsUniqSet (tyConsOfType ty')
                      fast = reachableFromTyConsSetWith fam_cache raw
                      needs_norm =
                        any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                          || any (\u -> isAlgDataTyCon u && u /= t && tyConName u `elemNameSet` scc_set)
                                 (nonDetEltsUniqSet (tyConsUnderFamily fam_cache ty'))
                  in if needs_norm
                       then mkUniqSet (reachableTyConsWith fam_cache fam_envs ty')
                       else fast
                | ty <- conTys t
                ]
      , isAlgDataTyCon t'
      , sameUnit t t'
      ]

-- | Collect the 'TyCon's reachable from any type-family subterm or cast inside
-- a synonym-expanded type. Normalisation can add or remove a 'TyCon' only if
-- that 'TyCon' belongs to this set.
tyConsUnderFamily :: FamReachCache -> Type -> UniqSet TyCon
tyConsUnderFamily fam_cache = go
  where
    go ty = case coreFullView ty of
      TyConApp tc args
        | isFamilyTyCon tc
        -> reachableFromTyConsSetWith fam_cache
             (tc : nonDetEltsUniqSet (tyConsOfTypes args))
        | otherwise
        -> unionManyUniqSets (map go args)
      AppTy f a -> go f `unionUniqSets` go a
      FunTy _ _ w a b -> go w `unionUniqSets` go a `unionUniqSets` go b
      ForAllTy _ bndr body -> go (binderType bndr) `unionUniqSets` go body
      DepFunTy _ b body -> go (varType b) `unionUniqSets` go (idMult b) `unionUniqSets` go body
      ExistsTy _ tv body -> go (varType tv) `unionUniqSets` go body
      DepDictTy b body -> go (varType b) `unionUniqSets` go body
      CastTy t co ->
        go t `unionUniqSets`
          reachableFromTyConsSetWith fam_cache (nonDetEltsUniqSet (tyConsOfType (CoercionTy co)))
      TermAppTy _ arg -> go arg
      ClassAppTy _ insts dict operand kind ->
        unionManyUniqSets (map go (dict : operand : kind : insts))
      _ -> emptyUniqSet

-- | Collect all @TRUSTED@-assumed algebraic 'TyCon' names reachable from
-- each algebraic 'TyCon' (including the 'TyCon' itself), across modules
-- and package boundaries. Memoised over the supplied universe.
-- See Note [The TRUSTED pragma].
assumedTrustedDepsFn
  :: FamReachCache -> FamInstEnvs -> NameSet -> [TyCon] -> TyCon -> [Name]
assumedTrustedDepsFn fam_cache fam_envs local_trusted_tcs universe =
  \tc -> fromMaybe (compute tc) (lookupNameEnv memo (tyConName tc))
  where
    is_assumed tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    memo = mkNameEnv [ (tyConName tc, compute tc) | tc <- universe ]
    compute tc
      | not (isAlgDataTyCon tc) = []
      | otherwise = nubSortNames (go emptyNameSet [tc])
    go _ [] = []
    go seen (t : ts)
      | tyConName t `elemNameSet` seen = go seen ts
      | otherwise =
          let seen' = extendNameSet seen (tyConName t)
              here  = [ tyConName t | is_assumed t ]
              next  = [ t'
                      | dc <- tyConDataCons t
                      , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                      , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                      , let ty' = expandTypeSynonyms ty
                            raw = nonDetEltsUniqSet (tyConsOfType ty')
                            fast = reachableFromTyConsSetWith fam_cache raw
                            tcs' = if any isOpenFamilyTyCon (nonDetEltsUniqSet fast)
                                     then reachableTyConsWith fam_cache fam_envs ty'
                                     else nonDetEltsUniqSet fast
                      , t' <- tcs'
                      , isAlgDataTyCon t'
                      , not (tyConName t' `elemNameSet` seen')
                      ]
          in here ++ go seen' (next ++ ts)

-- | Is a TyCon not strictly positive? Local and same-unit imported datatypes
-- share one SCC graph so cross-module @hs-boot@ cycles are detected. Any
-- TyCon discovered later (for example through synonym or family expansion)
-- computes its SCC on demand. The table is lazy, so each TyCon in the
-- universe is analysed at most once.
-- See Note [Positivity through type families and indices].
nonPositiveTyCon :: PosFamEnv -> FamReachCache -> FamInstEnvs -> Module -> NameSet -> NameSet
                 -> NameEnv ([TyCon], NameSet) -> [TyCon] -> TyCon -> Bool
nonPositiveTyCon pos_env fam_cache fam_envs this_mod local_trusted_tcs local_non_pos scc_env universe = \tc ->
  fromMaybe (compute tc) (lookupNameEnv memo (tyConName tc))
  where
    is_assumed_trusted tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    memo = mkNameEnv [ (tyConName tc, compute tc) | tc <- universe ]
    -- Lazily cache per-TyCon eq-spec cleanliness across all members of each SCC.
    eq_specs_memo = mkNameEnv
      [ ( tyConName m
        , not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names)
                   (concatMap dataConEqSpecPreds (tyConDataCons m)))
        )
      | (scc_members, scc_names) <- nonDetNameEnvElts scc_env
      , m <- scc_members
      ]
    compute tc
      | is_assumed_trusted tc = False
      | isLocal tc = tyConName tc `elemNameSet` local_non_pos
      | not (isAlgDataTyCon tc) = False
      | otherwise =
          let (scc_names, eq_clean) = sccOf tc
          in not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names tc)

    isLocal tc = nameModule_maybe (tyConName tc) == Just this_mod
    sccOf tc = case lookupNameEnv scc_env (tyConName tc) of
      Just (_, nms) -> (nms, eq_specs_memo)
      Nothing ->
        let (ms, nms) = fromMaybe ([tc], unitNameSet (tyConName tc))
                          (lookupNameEnv (computeDatatypeSccs fam_cache fam_envs [tc]) (tyConName tc))
        in (nms, mkEqSpecsClean pos_env fam_cache fam_envs ms nms)

-- | Lazily compute, for each member of a datatype SCC, whether its GADT
-- equality specs avoid reaching any member of the SCC or any opaque family.
mkEqSpecsClean :: PosFamEnv -> FamReachCache -> FamInstEnvs -> [TyCon] -> NameSet -> NameEnv Bool
mkEqSpecsClean pos_env fam_cache fam_envs scc_members scc_names = mkNameEnv
  [ ( tyConName m
    , not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names)
               (concatMap dataConEqSpecPreds (tyConDataCons m)))
    )
  | m <- scc_members
  ]

-- | Find the data and newtype declarations of the module that contain a
-- non-strictly-positive recursive occurrence, including mutual recursion
-- across @hs-boot@ files within the same unit.
-- See Note [Positivity through type families and indices].
findNonPositiveDatatypes :: PosFamEnv -> FamInstEnvs -> Module -> NameSet -> [TyCon] -> [TyCon]
findNonPositiveDatatypes pos_env fam_envs this_mod local_trusted_tcs tcs =
  [ tc
  | tc <- sortBy (\a b -> compareSpanAndName (nameSrcSpan (tyConName a)) (tyConName a)
                                             (nameSrcSpan (tyConName b)) (tyConName b)) local_tcs
  , not (is_assumed_trusted tc)
  , let (scc_members, scc_names) =
          fromMaybe ([tc], unitNameSet (tyConName tc))
                    (lookupNameEnv scc_env (tyConName tc))
        eq_clean = mkEqSpecsClean pos_env fam_cache fam_envs scc_members scc_names
        -- Report a local datatype if it fails strict positivity itself, or if
        -- a non-local mutually recursive partner (via hs-boot) fails strict
        -- positivity in their shared SCC.
        fails_itself = not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names tc)
        fails_imported_partner =
          any (\m -> nameModule_maybe (tyConName m) /= Just this_mod
                     && not (is_assumed_trusted m)
                     && not (isStrictlyPositiveDatatype pos_env fam_cache fam_envs eq_clean scc_names m))
              scc_members
  , fails_itself || fails_imported_partner
  ]
  where
    is_assumed_trusted tc =
      isAssumedTrustedTyCon tc || tyConName tc `elemNameSet` local_trusted_tcs
    -- The analysis includes generated TyCons, such as the representation
    -- TyCons of data family instances; the report leaves them out.
    local_tcs =
      [ tc
      | tc <- tcs
      , isAlgDataTyCon tc
      , nameModule_maybe (tyConName tc) == Just this_mod
      ]
    fam_cache = mkFamReachCache pos_env fam_envs local_tcs
    scc_env = computeDatatypeSccs fam_cache fam_envs local_tcs

{- Note [Positivity through type families and indices]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The positivity check looks for the recursive TyCons in the field types of a
constructor. A syntactic search is not enough:

  * A type family can hide the occurrence. In
      type family Self where Self = T
      data T = MkT (Self -> Void)
    the field never names T, but it is `T -> Void`. So the check first
    normalises a field type with the visible family instances
    ('normaliseField'). Then it follows every closed type family
    application that is left: it takes the TyCons on the right-hand sides of
    all equations of the family ('reachableTyCons'). A source table of a
    large elimination, such as `dP u` on a retained field, is such a family.

  * The check cannot see the types that an application of an open family,
    an abstract closed family (@CTF_Abstract@ from an @hs-boot@ file), a
    withheld source table (@T:f@), a pair placeholder (@P1:@ / @P2:@), or an
    unverified uninterpreted family (@U:f@) stands for. Such an application
    counts as an occurrence of every TyCon ('isOpaqueFamilyWith'). An
    ordinary closed type family with zero equations (@type family Emp x
    where {}@) or a non-withheld uninterpreted family (@U:f@) cannot gain
    new equations elsewhere, so it is not opaque; any recursive TyCon or
    risky variable in its arguments is still rejected.
    See Note [Equationless closed and uninterpreted families in positivity].

  * Promoted data constructors (such as @y ': ys@ or @'(x, y)@) are
    generative and carry no negative arrows of their own, so in strictly
    positive positions the check recurses structurally over their arguments
    ('isPromotedDataCon'). Negative positions still require 'no_risk'.
    By contrast, index-only arguments of @(:~:)@ and kind-based shortcuts
    for phantom-parameter datatypes must stay checked: an equality witness
    @(x :~: c (c ()))@ or @(b :~: c (c ()))@ with higher-kinded existential
    @c :: Type -> Type@ encodes non-termination with zero recursion.

  * A GADT index can relate an existential type variable to the datatype
    itself. In
      data R a where
        MkR :: (c (c Unit) -> Void) -> R (c Unit)
    no field names R, but a match on `x :: R (R Unit)` gives `c ~ R` by the
    injectivity of type application, so the field is `R (R Unit) -> Void`
    and `w x = case x of MkR f -> f x` applies its own argument. Agda rejects
    such a constructor with a universe check, because it quantifies over
    `Set -> Set`; Haskell has `Type :: Type`, so this check rejects it
    instead. Other evidence can determine an existential variable too: a
    constraint (an equality, a superclass equality, or `Typeable` with
    `eqT`), and also a field, such as `b :~: S` or `TypeRep b` in
      data S = forall b. MkS (b :~: S) (b -> N)
    where `w s@(MkS Refl f) = f s` applies its own argument. So a test of
    the constraints is not enough. Every existential variable whose kind
    can hold the type of a value ('kindHoldsTypes') counts as a variable
    that carries the recursive TyCons in a position that is not strictly
    positive: to the left of an
    arrow, also inside another TyCon such as `Ap c` for
    `newtype Ap c = Ap (c (c Unit))`, whose field uses its parameter. In a
    strictly positive position, such as the field `p x` of
    `AllCons :: p x -> All p xs -> All p (x : xs)`, the variable is
    harmless. A universally quantified parameter is not affected: the type
    of the scrutinee fixes it, so it cannot make the type of a field equal
    to the type of the scrutinee. The containers check its uses. A
    variable of a data kind can hold a type too: with
    `data Box = B (Type -> Type)`, an existential `b :: Box` can be `B R`.

  * The universal variables of each constructor of a container TyCon are
    replaced by the TyCon's own type variables in its fields, so that the
    check sees the parameters that the container's arguments carry, also for
    an imported container. The constructor's existential variables stay.

  * A higher-order container such as @FieldStep lit red ord es es'@ can take
    a partially applied recursive TyCon (such as @RStep@ or
    @PrimFieldReduction sig@) as a parameter. The supplied prefix arguments
    must satisfy the recursive occurrence rules, and the container parameter
    becomes an active recursive variable. Inside the container's constructors,
    any application headed by an active recursive variable requires all
    arguments to carry no recursive or risky variables.

  * Container arguments that carry only a bare first-order risky existential
    variable (not tied to a recursive TyCon, constraint, or higher-kinded
    existential) stay in the risky set inside the container instead of being
    promoted to recursive variables. That keeps negative positions and
    compound arguments rejected while allowing strictly positive indexed
    fields such as @red x x'@ in non-recursive polymorphic GADTs.

  * A recursive occurrence of a datatype in a constructor field can pass a
    GADT existential index into a parameter that occurs negatively in another
    constructor (such as @HC a b -> HC (Maybe a) (Maybe b)@ alongside
    @HCFn :: (a -> b) -> HC a b@) when the argument is a family-free,
    first-order generative type that appears as a strict subterm of one of
    the constructor's GADT @eq_spec@ right-hand sides reached strictly through
    generative non-family, non-recursive constructors
    ('isStrictGenerativeEqSpecSubterm'). Because nominal equality decomposes
    generative constructors injectively, any ground instantiation of the
    scrutinee's universal index strictly bounds the type depth of that
    argument, preventing self-application cycles while continuing to reject
    unbounded existentials, higher-kinded applications such as @c (c ())@,
    and type-family indices.

The normalisation uses a fuel bound, so that a looping family cannot make
the check loop.
-}

{- Note [Equationless closed and uninterpreted families in positivity]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A closed type family with no equations ('CTF Nothing') arises in four ways:

  1. A user declaration @type family Emp x where {}@. No other module can
     add equations to a closed family. An @hs-boot@ abstract closed family
     uses 'CTF_Abstract' instead.
  2. A withheld source table @T:f@ whose equations were omitted because the
     owner body was withheld. Another module or runtime context can equate it
     to an arbitrary type, so imported empty @T:f@ families stay opaque. A
     local certified @T:f@ ('SourceTableId' with 'NominalSourceTable') is not
     withheld during 'checkModuleTotality' (withholding runs later during
     interface generation), so a local empty-equation table such as an
     empty-domain @absurd :: Empty -> a@ has genuinely zero equations and is
     not opaque.
  3. Private pair-field placeholders @P1:f@ and @P2:f@, which stand for
     unevaluated pair components and must stay opaque.
  4. An uninterpreted term family @U:f@ created for a function without
     checked equations (such as @absurd :: Void -> a@ or a function over an
     indexed argument). As long as @U:f@ is not from an @hs-boot@ import and
     its owner @f@ is not withheld ('isWithheldBodyId'), no equations can be
     added to @U:f@ outside its defining module. Local @TyCon@s are also
     refreshed through 'tcg_type_env' ('pfe_resolve') so equations published
     after datatype declarations are always visible.

Because any recursive 'TyCon' or risky variable inside an argument of an
equationless family is already caught by 'tyConsOfType', 'tyCoVarsOfType',
and the unreduced-family rejection in 'strictlyPositiveInSet', treating cases
(1) and non-withheld (4) as non-opaque preserves strict positivity while
accepting empty closed families and uninterpreted calls such as @absurd v@.
-}

-- | Module-local family resolution and opacity policy for positivity checking.
-- See Note [Equationless closed and uninterpreted families in positivity].
data PosFamEnv = PosFamEnv
  { pfe_resolve       :: TyCon -> TyCon
  , pfe_is_source_imp :: Name -> Bool
  , pfe_safe_empty    :: !NameSet
  }

-- | Build a 'PosFamEnv' covering all closed and uninterpreted families
-- reachable from @seeds@.
-- See Note [Equationless closed and uninterpreted families in positivity].
mkPosFamEnv :: HscEnv -> TcGblEnv -> FamInstEnvs -> (Name -> Bool) -> [TyCon] -> IO PosFamEnv
mkPosFamEnv hsc_env tcg_env fam_envs is_source_imp seeds = do
  let this_mod = tcg_semantic_mod tcg_env
      resolve tc = case lookupTypeEnv (tcg_type_env tcg_env) (tyConName tc) of
        Just (ATyCon tc') -> tc'
        _                 -> tc
      fams = collectAllFams resolve fam_envs seeds
      candidates =
        [ tc
        | tc0 <- fams
        , let tc = resolve tc0
              nm = tyConName tc
              occ = getOccName nm
        , Just (CTF Nothing) <- [closedTypeFamily_maybe tc]
        , isJust (uninterpretedTermOcc occ)
          || (nameModule_maybe nm == Just this_mod && isJust (sourceTableTermOcc occ))
        ]
  safe_names <- foldM (check_one this_mod) emptyNameSet candidates
  pure PosFamEnv
    { pfe_resolve       = resolve
    , pfe_is_source_imp = is_source_imp
    , pfe_safe_empty    = safe_names
    }
  where
    check_one this_mod acc tc
      | nm `elemNameSet` acc = pure acc
      | is_source_imp nm     = pure acc
      | Just term_occ <- sourceTableTermOcc (getOccName nm)
      , Just mod_ <- nameModule_maybe nm
      , mod_ == this_mod
      = do
          orig_nc <- readMVar (nsNames (hsc_NC hsc_env))
          let safe = case lookupOrigNameCache orig_nc mod_ term_occ of
                Just owner_nm
                  | Just (AnId owner) <- lookupTypeEnv (tcg_type_env tcg_env) owner_nm
                  , not (isWithheldBodyId owner)
                  , SourceTableId _ tbl NominalSourceTable <- idDetails owner
                  -> tyConName tbl == nm
                _ -> False
          pure (if safe then extendNameSet acc nm else acc)
      | Just term_occ <- uninterpretedTermOcc (getOccName nm)
      , Just mod_ <- nameModule_maybe nm
      = do
          safe <- if mod_ == this_mod
            then do
              orig_nc <- readMVar (nsNames (hsc_NC hsc_env))
              pure $ case lookupOrigNameCache orig_nc mod_ term_occ of
                Just owner_nm
                  | Just (AnId owner) <- lookupTypeEnv (tcg_type_env tcg_env) owner_nm
                  -> not (isWithheldBodyId owner)
                _ -> False
            else if isInteractiveModule mod_
            then pure False
            else do
              owner_nm <- lookupNameCache (hsc_NC hsc_env) mod_ term_occ
              if is_source_imp owner_nm
                then pure False
                else case wiredInNameTyThing_maybe owner_nm of
                  Just (AnId owner) -> pure (not (isWithheldBodyId owner))
                  Just _            -> pure False
                  Nothing -> do
                    mb_thing <- lookupType hsc_env owner_nm
                    case mb_thing of
                      Just (AnId owner) -> pure (not (isWithheldBodyId owner))
                      Just _            -> pure False
                      Nothing
                        | isWiredInName owner_nm -> pure False
                        | otherwise -> do
                            res <- initIfaceLoad hsc_env (importDecl owner_nm)
                            pure $ case res of
                              Succeeded (AnId owner) -> not (isWithheldBodyId owner)
                              _                      -> False
          pure (if safe then extendNameSet acc nm else acc)
      | otherwise = pure acc
      where
        nm = tyConName tc

-- | Collect all family 'TyCon's reachable from @seeds@, same-unit algebraic
-- datatype fields, and closed-family equation right-hand sides.
collectAllFams :: (TyCon -> TyCon) -> FamInstEnvs -> [TyCon] -> [TyCon]
collectAllFams resolve fam_envs = go emptyNameSet emptyNameSet []
  where
    go _ _ acc [] = acc
    go seen_d seen_f acc (tc0 : rest)
      | isFamilyTyCon tc =
          if nm `elemNameSet` seen_f
            then go seen_d seen_f acc rest
            else
              let rhs_tcs = nonDetEltsUniqSet $ unionManyUniqSets
                    [ let ty = expandTypeSynonyms (coAxBranchRHS br)
                          raw_set = tyConsOfType ty
                      in if any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
                           then tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
                           else raw_set
                    | br <- closedFamilyBranches tc
                    ]
                  more = [ t' | t' <- rhs_tcs, isFamilyTyCon (resolve t') ]
              in go seen_d (extendNameSet seen_f nm) (tc : acc) (more ++ rest)
      | isAlgDataTyCon tc
      , not (nm `elemNameSet` seen_d) =
          let u = fmap moduleUnit (nameModule_maybe nm)
              raw_tcs = nonDetEltsUniqSet $ tyConsOfTypes
                [ expandTypeSynonyms ty
                | dc <- tyConDataCons tc
                , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                ]
              more = [ t' | t' <- raw_tcs
                          , let t'' = resolve t'
                          , isFamilyTyCon t''
                            || (isAlgDataTyCon t''
                                && fmap moduleUnit (nameModule_maybe (tyConName t'')) == u) ]
          in go (extendNameSet seen_d nm) seen_f acc (more ++ rest)
      | otherwise = go seen_d seen_f acc rest
      where
        tc = resolve tc0
        nm = tyConName tc

-- | Memoised map from a closed type family 'TyCon' to the deduplicated set of
-- 'TyCon's reachable through its equations.
type FamReachCache = TyCon -> UniqSet TyCon

-- | Build a per-module closed-family reachability cache covering all closed
-- families reachable from @seeds@ and from the constructor signatures of
-- same-unit algebraic datatypes reachable from @seeds@. Each closed-family
-- equation RHS is expanded and scanned at most once.
mkFamReachCache :: PosFamEnv -> FamInstEnvs -> [TyCon] -> FamReachCache
mkFamReachCache pos_env fam_envs seeds = \tc0 ->
  let tc = pfe_resolve pos_env tc0
  in fromMaybe (reachableFromTyConsSet pos_env fam_envs [tc]) (lookupNameEnv fam_env (tyConName tc))
  where
    -- Collect initial closed families from @seeds@ and same-unit datatype fields.
    seed_fams = collectFams emptyNameSet emptyNameSet seeds []

    collectFams _ _ [] acc = acc
    collectFams seen_d seen_f (tc0 : rest) acc
      | isFamilyTyCon tc =
          if tyConName tc `elemNameSet` seen_f
            then collectFams seen_d seen_f rest acc
            else collectFams seen_d (extendNameSet seen_f (tyConName tc)) rest (tc : acc)
      | isAlgDataTyCon tc
      , not (tyConName tc `elemNameSet` seen_d) =
          let u = fmap moduleUnit (nameModule_maybe (tyConName tc))
              raw_tcs = nonDetEltsUniqSet $ tyConsOfTypes
                [ expandTypeSynonyms ty
                | dc <- tyConDataCons tc
                , let (_, _, _, theta, orig_args, _) = dataConFullSig dc
                , ty <- dataConEqSpecPreds dc ++ theta ++ map scaledThing orig_args
                ]
              more = [ t' | t' <- raw_tcs
                          , let t'' = pfe_resolve pos_env t'
                          , isFamilyTyCon t''
                            || (isAlgDataTyCon t''
                                && fmap moduleUnit (nameModule_maybe (tyConName t'')) == u) ]
          in collectFams (extendNameSet seen_d (tyConName tc)) seen_f (more ++ rest) acc
      | otherwise = collectFams seen_d seen_f rest acc
      where
        tc = pfe_resolve pos_env tc0

    -- Build the closed-family dependency graph once.
    fam_graph = buildGraph emptyNameSet seed_fams
    buildGraph _ [] = []
    buildGraph seen (fam0 : fams)
      | tyConName fam `elemNameSet` seen = buildGraph seen fams
      | otherwise =
          let direct = directFamTyCons pos_env fam_envs fam
              next_fams = [ tc | tc <- nonDetEltsUniqSet direct
                               , isFamilyTyCon (pfe_resolve pos_env tc)
                               , tyConName tc /= tyConName fam ]
          in (fam, direct, next_fams)
               : buildGraph (extendNameSet seen (tyConName fam)) (next_fams ++ fams)
      where
        fam = pfe_resolve pos_env fam0

    fam_sccs = stronglyConnCompFromEdgedVerticesUniq
      [ DigraphNode (fam, direct, next_fams) (tyConName fam) (map tyConName next_fams)
      | (fam, direct, next_fams) <- fam_graph
      ]

    -- Fold SCCs in reverse topological order so downstream families are already cached.
    fam_env = foldl' addScc emptyNameEnv fam_sccs
      where
        addScc env scc =
          let members = flattenSCC scc
              combined = unionManyUniqSets $
                [ mkUniqSet [fam] `unionUniqSets` direct
                | (fam, direct, _) <- members ]
                ++ [ cached
                   | (_, _, nexts) <- members
                   , nxt <- nexts
                   , Just cached <- [lookupNameEnv env (tyConName nxt)]
                   ]
          in extendNameEnvList env [ (tyConName fam, combined) | (fam, _, _) <- members ]

-- | Direct 'TyCon's mentioned by the equations of a closed type family.
directFamTyCons :: PosFamEnv -> FamInstEnvs -> TyCon -> UniqSet TyCon
directFamTyCons pos_env fam_envs fam =
  unionManyUniqSets
    [ let raw_set = tyConsOfType ty
      in if any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
           then tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
           else raw_set
    | branch <- closedFamilyBranchesWith pos_env fam
    , let ty = expandTypeSynonyms (coAxBranchRHS branch)
    ]

-- | Normalise the type families of a constructor field.
-- See Note [Positivity through type families and indices].
normaliseField :: FamInstEnvs -> Type -> Type
normaliseField fam_envs ty =
  let ty' = expandTypeSynonyms ty
  in if any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType ty'))
       then reductionReducedType (normaliseTypeWithFuel 64 fam_envs Nominal ty')
       else ty'

-- | Normalise only if the outer head is a type family application.
whnfField :: FamInstEnvs -> Type -> Type
whnfField fam_envs ty = case splitAppTys (coreFullView ty) of
  (fun, _) | Just tc <- tyConAppTyCon_maybe (coreFullView fun)
           , isFamilyTyCon tc
           -> normaliseField fam_envs ty
  _        -> ty

-- | The TyCons that a type mentions after normalisation, including the TyCons
-- on the right-hand sides of the closed family equations that it reaches.
-- See Note [Positivity through type families and indices].
reachableTyConsWith :: FamReachCache -> FamInstEnvs -> Type -> [TyCon]
reachableTyConsWith fam_cache fam_envs ty0 =
  reachableFromTyConsWith fam_cache fam_envs
    (nonDetEltsUniqSet (tyConsOfType (normaliseField fam_envs ty0)))

-- | Cached variant of 'reachableFromTyConsSet' returning a 'UniqSet'.
reachableFromTyConsSetWith :: FamReachCache -> [TyCon] -> UniqSet TyCon
reachableFromTyConsSetWith fam_cache initial_tcs =
  unionManyUniqSets (mkUniqSet initial_tcs : [ fam_cache tc | tc <- initial_tcs, isFamilyTyCon tc ])

-- | Expand an initial list of 'TyCon's using the per-module closed-family
-- reachability cache.
reachableFromTyConsWith :: FamReachCache -> FamInstEnvs -> [TyCon] -> [TyCon]
reachableFromTyConsWith fam_cache _ initial_tcs =
  nonDetEltsUniqSet (reachableFromTyConsSetWith fam_cache initial_tcs)

-- | Set-returning uncached closed-family reachability fallback.
reachableFromTyConsSet :: PosFamEnv -> FamInstEnvs -> [TyCon] -> UniqSet TyCon
reachableFromTyConsSet pos_env fam_envs initial_tcs =
  go seen0 (concatMap familyRhss fams0) (mkUniqSet initial_tcs)
  where
    fams0 = [ tc' | tc <- initial_tcs, let tc' = pfe_resolve pos_env tc, isFamilyTyCon tc' ]
    seen0 = mkNameSet (map tyConName fams0)

    go _ [] acc = acc
    go seen (ty : tys) acc =
      let raw_set = tyConsOfType ty
          -- Closed family applications in a branch RHS are already traversed
          -- transitively via 'familyRhss', and synonyms are already expanded.
          -- Only normalise the RHS when it mentions an open family.
          tc_set
            | any isOpenFamilyTyCon (nonDetEltsUniqSet raw_set)
            = tyConsOfType (normaliseField fam_envs ty) `unionUniqSets` raw_set
            | otherwise
            = raw_set
          new_tcs = nonDetEltsUniqSet (tc_set `minusUniqSet` acc)
          fams    = [ tc' | tc <- new_tcs
                          , let tc' = pfe_resolve pos_env tc
                          , isFamilyTyCon tc'
                          , not (tyConName tc' `elemNameSet` seen) ]
          seen'   = extendNameSetList seen (map tyConName fams)
      in go seen' (concatMap familyRhss fams ++ tys) (acc `unionUniqSets` tc_set)

    familyRhss fam = map (expandTypeSynonyms . coAxBranchRHS) (closedFamilyBranchesWith pos_env fam)

-- | The equations of a closed type family.
closedFamilyBranches :: TyCon -> [CoAxBranch]
closedFamilyBranches fam =
  maybe [] (fromBranches . coAxiomBranches) (closedFamilyTyConCoAxiom_maybe fam)

-- | The equations of a closed type family after refreshing local 'TyCon's.
closedFamilyBranchesWith :: PosFamEnv -> TyCon -> [CoAxBranch]
closedFamilyBranchesWith pos_env = closedFamilyBranches . pfe_resolve pos_env

-- | Is this family opaque for strict-positivity checking?
-- See Note [Equationless closed and uninterpreted families in positivity].
isOpaqueFamilyWith :: PosFamEnv -> TyCon -> Bool
isOpaqueFamilyWith pos_env tc0 =
  let tc = pfe_resolve pos_env tc0
  in isFamilyTyCon tc
       && (case closedTypeFamily_maybe tc of
             Just (CTF (Just _))     -> False
             Just (CTF_Scoped _ _ _) -> False
             Just (CTF Nothing)      -> isOpaqueEmptyClosed pos_env tc
             Just CTF_Abstract       -> True
             Just (CTF_BuiltIn _)    -> True
             Nothing                 -> True)
       && kindHoldsTypes (tyConResKind tc)

-- | True if an equationless closed family ('CTF Nothing') can stand for
-- hidden equations (withheld @T:@ tables, @P1:/P2:@ placeholders, @hs-boot@
-- imports, or unverified @U:@ families).
isOpaqueEmptyClosed :: PosFamEnv -> TyCon -> Bool
isOpaqueEmptyClosed pos_env tc
  | pfe_is_source_imp pos_env nm    = True
  | isJust (sourceTableTermOcc occ) =
      not (nm `elemNameSet` pfe_safe_empty pos_env)
  | isSourcePairOcc occ             = True
  | isJust (uninterpretedTermOcc occ) =
      not (nm `elemNameSet` pfe_safe_empty pos_env)
  | otherwise                       = False
  where
    nm  = tyConName tc
    occ = getOccName nm
    isSourcePairOcc o =
      isTcOcc o && ("P1:" `isPrefixOf` occNameString o || "P2:" `isPrefixOf` occNameString o)

-- | Can a type of this kind be, or contain, the type of a value? A kind can
-- when it mentions @TYPE@, @CONSTRAINT@, a type family, a class, an abstract
-- datatype, a variable of such a kind, or a datatype whose instantiated
-- constructor fields or existential kinds hold types, as @data Box = B
-- (Type -> Type)@ or @[Type]@ has. So @Natural@, @[Natural]@, @Bool -> Bool@
-- and @UTerm n@ with @n :: Nat@ cannot.
-- See Note [Positivity through type families and indices].
kindHoldsTypes :: Kind -> Bool
kindHoldsTypes = fst . kindHoldsTypesState emptyNameSet

-- | Variant of 'kindHoldsTypes' that threads a set of algebraic 'TyCon's
-- already proven not to hold types when applied to type-free arguments.
kindHoldsTypesState :: NameSet -> Kind -> (Bool, NameSet)
kindHoldsTypesState known_safe k0 = case go emptyNameSet known_safe k0 of
  (True, _)      -> (True, known_safe)
  res@(False, _) -> res
  where
    -- @seen@ tracks algebraic TyCons on the current path when their arguments
    -- can hold types or are unsaturated; @no_types@ caches algebraic TyCons
    -- already proven not to hold types on type-free saturated arguments,
    -- avoiding exponential re-walks of mutually recursive first-order syntax
    -- datatypes.
    go :: NameSet -> NameSet -> Kind -> (Bool, NameSet)
    go seen no_types k = case coreFullView k of
      TyVarTy tv -> go seen no_types (varType tv)

      TyConApp tc args
        | isTypeTc tc || isFamilyTyCon tc || isClassTyCon tc
          || isAbstractTyCon tc || isTypeSynonymTyCon tc
        -> (True, no_types)
        | isAlgTyCon tc
        -> if length args == tyConArity tc
             then case anyState (go seen) no_types args of
                    (False, no_types1)
                      | tyConName tc `elemNameSet` no_types1
                      -> (False, no_types1)
                      | otherwise
                      -> let no_types2 = extendNameSet no_types1 (tyConName tc)
                         in anyState (conHoldsTypes seen args) no_types2 (tyConDataCons tc)
                    (True, _)
                      | tyConName tc `elemNameSet` seen
                      -> (True, no_types)
                      | otherwise
                      -> let seen' = extendNameSet seen (tyConName tc)
                         in anyState (conHoldsTypes seen' args) no_types (tyConDataCons tc)
             else if tyConName tc `elemNameSet` seen
                    then anyState (go seen) no_types args
                    else let seen' = extendNameSet seen (tyConName tc)
                         in anyState (conHoldsTypes seen' args) no_types (tyConDataCons tc)
        | otherwise
        -> anyState (go seen) no_types args

      AppTy f a -> orState (go seen) no_types f a

      FunTy { ft_arg = arg, ft_res = res } -> orState (go seen) no_types arg res

      ForAllTy _ bndr body -> orState (go seen) no_types (binderType bndr) body

      DepFunTy _ b body -> orState (go seen) no_types (varType b) body

      ExistsTy _ tv body -> orState (go seen) no_types (varType tv) body

      DepDictTy b body -> orState (go seen) no_types (varType b) body

      CastTy t _ -> go seen no_types t

      LitTy _ -> (False, no_types)

      CoercionTy _ -> (False, no_types)

      TermVarTy v -> go seen no_types (varType v)

      TermAppTy f arg -> orState (go seen) no_types (varType f) arg

      ClassAppTy _ insts dict operand kind ->
        anyState (go seen) no_types (dict : operand : kind : insts)

    isTypeTc tc = tc `hasKey` tYPETyConKey || tc `hasKey` cONSTRAINTTyConKey

    orState f st x y = case f st x of
      res@(True, _) -> res
      (False, st')  -> f st' y

    anyState _ st [] = (False, st)
    anyState f st (x : xs) = case f st x of
      res@(True, _) -> res
      (False, st')  -> anyState f st' xs

    conHoldsTypes :: NameSet -> [Type] -> NameSet -> DataCon -> (Bool, NameSet)
    conHoldsTypes seen' args no_types dc =
      let (univ_tvs, ex_tvs, _, _, orig_args, _) = dataConFullSig dc
          (univ_args, extra_args) = splitAt (length univ_tvs) args
          (bound_tvs, bound_args) = unzip
            [ (tv, arg) | (tv, arg) <- zip univ_tvs univ_args
                        , not (isCoercionTy arg) ]
          rem_univ_tvs = drop (length univ_args) univ_tvs
          tys_to_check
            | null bound_tvs
            = map varType rem_univ_tvs
                ++ map varType ex_tvs
                ++ map scaledThing orig_args
                ++ extra_args
            | otherwise
            = let src_fvs = tyCoVarsOfTypes (map varType rem_univ_tvs
                                             ++ map varType ex_tvs
                                             ++ map scaledThing orig_args)
                  subst0 = extendSubstInScopeSetFromSource
                             (mkTvSubstPrs (zip bound_tvs bound_args)) src_fvs
                  (subst1, rem_univ_tvs') = substVarBndrs subst0 rem_univ_tvs
                  (subst2, ex_tvs') = substVarBndrs subst1 ex_tvs
              in map varType rem_univ_tvs'
                   ++ map varType ex_tvs'
                   ++ map (substTy subst2 . scaledThing) orig_args
                   ++ extra_args
      in anyState (go seen') no_types tys_to_check

-- | Does @ty@ contain a non-family, non-synonym 'TyCon' in @rec_tcs@ outside
-- any type-family application or coercion? Normalisation cannot remove such
-- an occurrence.
hasDirectRecTyCon :: NameSet -> Type -> Bool
hasDirectRecTyCon rec_tcs = go
  where
    go ty = case coreFullView ty of
      TyConApp tc args
        | isFamilyTyCon tc || isTypeSynonymTyCon tc -> False
        | tyConName tc `elemNameSet` rec_tcs        -> True
        | otherwise                                 -> any go args
      FunTy _ _ w a b       -> go w || go a || go b
      AppTy f a             -> go f || go a
      ForAllTy _ bndr b     -> go (binderType bndr) || go b
      DepFunTy _ bndr b     -> go (varType bndr) || go (idMult bndr) || go b
      ExistsTy _ tv b       -> go (varType tv) || go b
      DepDictTy d b         -> go (varType d) || go b
      CastTy t _            -> go t
      TermAppTy _ a         -> go a
      ClassAppTy _ is d o k -> go d || go o || go k || any go is
      _                     -> False

-- | Does a type reach one of the given TyCons, or an opaque family?
mentionsTyConsWith :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameSet -> Type -> Bool
mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty
  | hasDirectRecTyCon rec_tcs ty = True
  | otherwise =
      let ty' = expandTypeSynonyms ty
      in hasDirectRecTyCon rec_tcs ty'
           || let fast = nonDetEltsUniqSet $
                    reachableFromTyConsSetWith fam_cache (nonDetEltsUniqSet (tyConsOfType ty'))
              in any (\tc -> tyConName tc `elemNameSet` rec_tcs || isOpaqueFamilyWith pos_env tc || isOpenFamilyTyCon tc) fast
                   && any (\tc -> tyConName tc `elemNameSet` rec_tcs || isOpaqueFamilyWith pos_env tc)
                          (reachableTyConsWith fam_cache fam_envs ty')

-- | Does a kind contain a function or quantifier arrow?
hasHigherKinded :: Kind -> Bool
hasHigherKinded k = case coreFullView k of
  FunTy {}        -> True
  ForAllTy {}     -> True
  DepFunTy {}     -> True
  TyConApp _ args -> any hasHigherKinded args
  AppTy f a       -> hasHigherKinded f || hasHigherKinded a
  CastTy t _      -> hasHigherKinded t
  _               -> False

-- | Check that every constructor of a data or newtype declaration is strictly
-- positive with respect to its mutually recursive SCC.
isStrictlyPositiveDatatype :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameEnv Bool
                           -> NameSet -> TyCon -> Bool
isStrictlyPositiveDatatype pos_env fam_cache fam_envs scc_eq_specs_clean scc_names tc =
  fromMaybe True (lookupNameEnv scc_eq_specs_clean (tyConName tc))
    && go_dcs emptyNameSet (tyConDataCons tc)
  where
    go_dcs _ [] = True
    go_dcs safe0 (dc : dcs) = case strictlyPositiveCon safe0 dc of
      (True, safe1) -> go_dcs safe1 dcs
      (False, _)    -> False

    strictlyPositiveCon :: NameSet -> DataCon -> (Bool, NameSet)
    strictlyPositiveCon safe0 dc =
      let (_, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
          arg_binders = dataConRepArgBinders dc ++ repeat Nothing
          eq_rhss = [ expandTypeSynonyms rhs | spec <- eq_spec, let (_, rhs) = eqSpecPair spec ]
          collect_risky (s, acc) tv = case kindHoldsTypesState s (tyVarKind tv) of
            (True, s')  -> (s', tv : acc)
            (False, s') -> (s', acc)
          (safe1, risky_list) = foldl' collect_risky (safe0, []) ex_tvs
          risky = mkVarSet risky_list
          hk_risky = [ tv | tv <- risky_list, hasHigherKinded (tyVarKind tv) ]
          theta_fvs = tyCoVarsOfTypes theta
          eq_spec_fvs = tyCoVarsOfTypes (dataConEqSpecPreds dc)
          arg_infos
            | isEmptyVarSet risky = []
            | otherwise =
                [ (ty, tyCoVarsOfType ty)
                | arg <- orig_args
                , let raw = scaledThing arg
                , not (isEmptyVarSet (tyCoVarsOfType raw `intersectVarSet` risky))
                , let ty = normaliseField fam_envs raw
                ]
          -- Existential variables that appear in @theta@ or alongside a
          -- recursive TyCon inside a non-recursive container field can never
          -- be sealed.
          rec_linked_risky
            | isEmptyVarSet risky = emptyVarSet
            | otherwise = mkVarSet
                [ tv
                | tv <- risky_list
                , tv `elemVarSet` theta_fvs
                  || any (\(ty, fvs) ->
                       tv `elemVarSet` fvs
                         && not (isDirectRecApp ty)
                         && mentionsTyConsWith pos_env fam_cache fam_envs scc_names ty)
                         arg_infos
                ]
          -- Compute sealed equational-law existentials (and sealed retained
          -- field binders) of @dc@.
          -- See Note [Sealed equational-law existentials in positivity].
          sealed_ex
            | isEmptyVarSet risky = emptyVarSet
            | otherwise =
                let init_ex = mkVarSet
                      [ tv
                      | tv <- risky_list
                      , not (tv `elemVarSet` eq_spec_fvs)
                      , not (tv `elemVarSet` rec_linked_risky)
                      ]
                    field_slots =
                      [ (mb, expandTypeSynonyms (scaledThing arg))
                      | (mb, arg) <- zip arg_binders orig_args ]
                    init_ret = mkVarSet
                      [ b
                      | (Just b, field_ty) <- field_slots
                      , not (b `elemVarSet` eq_spec_fvs)
                      , not (b `elemVarSet` theta_fvs)
                      , not (mentionsTyConsWith pos_env fam_cache fam_envs scc_names field_ty)
                      , isEmptyVarSet (tyCoVarsOfType field_ty `intersectVarSet` risky)
                      ]
                in computeSealedLawVars pos_env fam_cache fam_envs safe1 scc_names
                     rec_linked_risky risky init_ex init_ret field_slots
          -- An unsealed existential variable that appears alongside an
          -- unsealed higher-kinded risky variable in a field can be equated
          -- to a higher-kinded application, so treat it as carrying a
          -- recursive occurrence across all fields.
          unsealed_hk = [ tv | tv <- hk_risky, not (tv `elemVarSet` sealed_ex) ]
          eq_risky
            | isEmptyVarSet risky = emptyVarSet
            | otherwise =
                rec_linked_risky `unionVarSet` mkVarSet
                  [ tv
                  | tv <- risky_list
                  , not (tv `elemVarSet` sealed_ex)
                  , not (hasHigherKinded (tyVarKind tv))
                  , any (\(_, fvs) ->
                      tv `elemVarSet` fvs && any (`elemVarSet` fvs) unsealed_hk)
                      arg_infos
                  ]
          check_field raw_ty
            | not (isEmptyVarSet sealed_ex)
            , not (isEmptyVarSet (tyCoVarsOfType (expandTypeSynonyms raw_ty) `intersectVarSet` sealed_ex))
            = True
            | otherwise
            = strictlyPositiveInSet pos_env fam_cache fam_envs scc_eq_specs_clean safe1
                scc_names eq_risky risky eq_rhss raw_ty
          ok = not (any (mentionsTyConsWith pos_env fam_cache fam_envs scc_names) theta)
                 && all (check_field . scaledThing) orig_args
      in (ok, safe1)

    isDirectRecApp ty = case tyConAppTyCon_maybe (coreFullView ty) of
      Just hd -> tyConName hd `elemNameSet` scc_names
      Nothing -> False

{- Note [Sealed equational-law existentials in positivity]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
A constructor can existentially quantify an operation over a polymorphic
carrier and bundle equational laws for that operation, for example:

  data Assoc a where
    MkAssoc :: forall a (op :: a -> a -> a).
               (foreach (x :: a) -> op (op x x) x :~: x) -> Assoc a

  data SemigroupBundle a where
    MkSemigroup :: forall a (op :: a %U -> a %U -> a).
                   (foreach (x :: a) -> foreach (y :: a) -> Inspect (op x y)) ->
                   IsSemigroup op ->
                   SemigroupBundle a

Because @a :: Type@ can be instantiated to @Type@, 'kindHoldsTypes' puts @op@
in the risky existential set. In general, a higher-kinded existential @c@ in
an equality field can encode non-termination without recursion:

  data BadEqIndex (a :: Type) (b :: Type) where
    MkBadEqIndex :: forall (c :: Type -> Type) (b :: Type).
                    (b :~: c (c ())) -> BadEqIndex (c ()) b

  data BadEqNoEqSpec (a :: Type) (b :: Type) where
    MkBadEqNoEqSpec :: forall (c :: Type -> Type) (a :: Type) (b :: Type).
                       (a :~: c ()) -> (b :~: c (c ())) -> BadEqNoEqSpec a b

Every such exploit must either identify @c@ with an outer type constructor
(through @eq_spec@, @theta@, or an equality mentioning a universal parameter
or concrete type constructor) or store a value of a type built from @c@.

'computeSealedLawVars' finds the greatest fixpoint of existential variables
@sealed_ex@ (and optional retained field binders @sealed_ret@ such as the
identity element @e@ in a monoid bundle) such that:

  1. No variable in @sealed_ex@ appears in @eq_spec@, in @theta@, or
     alongside a recursive 'TyCon' in any field.
  2. Every constructor field that mentions @sealed_ex@ or @sealed_ret@ is a
     sealed equality-law field ('is_law_field'): after peeling @forall@ and
     @foreach@ binders whose kinds are ambient-safe, the body is a non-recursive
     algebraic container (such as @(:~:)@, @Inspect@, @IsSemigroup@, or
     @IsMonoid@) whose constructors have no existentials and no active @theta@,
     whose active and @eq_spec@-linked parameters receive only sealed law terms
     ('is_law_term'), and whose active fields are recursively sealed law fields.
  3. A sealed law term contains only variables from @sealed_ex@ and local law
     binders, applications, and promoted data constructors of non-type-holding
     kinds. It contains no universal parameters, no concrete type constructors
     such as @()@, no type families, and no arrows.

When the enclosing datatype is later used as a container inside another
recursive datatype (such as @data WrapAssoc = MkWrapAssoc (Assoc WrapAssoc)@),
'strictlyPositiveInSet' checks the constructor fields directly without sealing,
so negative occurrences of the carrier @a@ under @foreach (x :: a)@ stay
rejected.
-}

-- | Compute the greatest fixpoint of sealed equational-law existential
-- variables of a constructor.
-- See Note [Sealed equational-law existentials in positivity].
computeSealedLawVars
  :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameSet -> NameSet
  -> VarSet -> VarSet -> VarSet -> VarSet -> [(Maybe Id, Type)]
  -> VarSet
computeSealedLawVars pos_env fam_cache fam_envs safe_kinds scc_names
                     rec_linked risky init_ex init_ret field_slots =
  fix init_ex init_ret
  where
    kindHolds k = fst (kindHoldsTypesState safe_kinds k)

    top_forbidden = risky `unionVarSet` rec_linked

    safe_ambient forbidden ty =
      let ty' = expandTypeSynonyms ty
          fvs = tyCoVarsOfType ty'
      in isEmptyVarSet (fvs `intersectVarSet` forbidden)
           && not (mentionsTyConsWith pos_env fam_cache fam_envs scc_names ty')

    is_law_term allowed_ex local_vars ty0 = case coreFullView (expandTypeSynonyms ty0) of
      TyVarTy tv  -> tv `elemVarSet` allowed_ex || tv `elemVarSet` local_vars
      TermVarTy v -> v `elemVarSet` local_vars
      AppTy f a   -> is_law_term allowed_ex local_vars f && is_law_term allowed_ex local_vars a
      TyConApp tc args
        | isPromotedDataCon tc
        , not (kindHolds (tyConResKind tc))
        -> all (is_law_term allowed_ex local_vars) args
      _ -> False

    is_law_field seen forbidden allowed_ex local_vars ty0 =
      let ty = expandTypeSynonyms ty0
      in if any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType ty))
           then False
           else case coreFullView ty of
             ForAllTy _ bndr body ->
               let tv = binderVar bndr
               in safe_ambient forbidden (binderType bndr)
                    && is_law_field seen (delVarSet forbidden tv) (delVarSet allowed_ex tv)
                         (extendVarSet local_vars tv) body
             DepFunTy _ bndr body ->
               safe_ambient forbidden (varType bndr)
                 && safe_ambient forbidden (idMult bndr)
                 && is_law_field seen (delVarSet forbidden bndr) (delVarSet allowed_ex bndr)
                      (extendVarSet local_vars bndr) body
             TyConApp c args
               | isAlgDataTyCon c
               , not (tyConName c `elemNameSet` seen)
               , not (tyConName c `elemNameSet` scc_names)
               , let c_tvs = tyConTyVars c
               , equalLength args c_tvs
               -> let pairs = zip c_tvs args
                      active_c = mkVarSet
                        [ tv | (tv, arg) <- pairs
                             , not (isEmptyVarSet (tyCoVarsOfType (expandTypeSynonyms arg)
                                                     `intersectVarSet` allowed_ex)) ]
                      active_args_ok =
                        all (\(_, arg) -> is_law_term allowed_ex local_vars arg)
                            [ p | p@(tv, _) <- pairs, tv `elemVarSet` active_c ]
                      other_args_ok =
                        all (\(_, arg) -> safe_ambient forbidden arg)
                            [ p | p@(tv, _) <- pairs, not (tv `elemVarSet` active_c) ]
                      sub_local = mkVarSet
                        [ tv | (tv, arg) <- pairs
                             , not (tv `elemVarSet` active_c)
                             , is_law_term allowed_ex local_vars arg ]
                      seen' = extendNameSet seen (tyConName c)
                      check_con cdc =
                        let (univ_tvs, ex_tvs', eq_spec', theta', orig_args', _) = dataConFullSig cdc
                            inst = substTyWithUnchecked univ_tvs (mkTyVarTys c_tvs)
                            eqs = [ (inst (mkTyVarTy l), inst r)
                                  | s <- eq_spec', let (l, r) = eqSpecPair s ]
                            eq_linked = closeEqActive active_c eqs
                            eq_specs_ok =
                              all (\(l, r) ->
                                    if isEmptyVarSet (tyCoVarsOfType l `intersectVarSet` eq_linked)
                                         && isEmptyVarSet (tyCoVarsOfType r `intersectVarSet` eq_linked)
                                      then True
                                      else is_law_term active_c sub_local l
                                             && is_law_term active_c sub_local r)
                                  eqs
                            dc_theta = map (expandTypeSynonyms . inst) theta'
                            theta_ok = all (safe_ambient active_c) dc_theta
                            arg_bndrs' = dataConRepArgBinders cdc ++ repeat Nothing
                            field_slots' =
                              [ (mb, expandTypeSynonyms (inst (scaledThing a)))
                              | (mb, a) <- zip arg_bndrs' orig_args' ]
                            cdc_ret_ids = mkVarSet
                              [ b | (Just b, fty) <- field_slots'
                                  , safe_ambient active_c fty ]
                            sub_local' = sub_local `unionVarSet` cdc_ret_ids
                            fields_ok = all (\(_, fty) ->
                              let fvs = tyCoVarsOfType fty
                                  uses_active = not (isEmptyVarSet (fvs `intersectVarSet` active_c))
                                  uses_ret    = not (isEmptyVarSet (fvs `intersectVarSet` cdc_ret_ids))
                              in if uses_active || uses_ret
                                   then is_law_field seen' active_c active_c sub_local' fty
                                   else safe_ambient active_c fty)
                              field_slots'
                        in null ex_tvs' && eq_specs_ok && theta_ok && fields_ok
                  in not (isEmptyVarSet active_c)
                       && active_args_ok
                       && other_args_ok
                       && all check_con (tyConDataCons c)
             _ -> False

    fix cand_ex cand_ret
      | isEmptyVarSet cand_ex = emptyVarSet
      | otherwise =
          let (bad_ex, bad_ret) = foldl' check_slot (emptyVarSet, emptyVarSet) field_slots
          in if isEmptyVarSet bad_ex && isEmptyVarSet bad_ret
               then cand_ex
               else fix (cand_ex `minusVarSet` bad_ex) (cand_ret `minusVarSet` bad_ret)
      where
        check_slot (acc_ex, acc_ret) (_, fty) =
          let fvs = tyCoVarsOfType fty
              hit_ex  = fvs `intersectVarSet` cand_ex
              hit_ret = fvs `intersectVarSet` cand_ret
          in if isEmptyVarSet hit_ex && isEmptyVarSet hit_ret
               then (acc_ex, acc_ret)
               else if is_law_field emptyNameSet top_forbidden cand_ex cand_ret fty
                      then (acc_ex, acc_ret)
                      else (acc_ex `unionVarSet` hit_ex, acc_ret `unionVarSet` hit_ret)

-- | Close a set of active type variables under constructor GADT equalities.
closeEqActive :: VarSet -> [(Type, Type)] -> VarSet
closeEqActive tvs eqs =
  let step acc (l, r)
        | not (isEmptyVarSet (tyCoVarsOfType l `intersectVarSet` acc))
          || not (isEmptyVarSet (tyCoVarsOfType r `intersectVarSet` acc))
        = acc `unionVarSet` tyCoVarsOfType l `unionVarSet` tyCoVarsOfType r
        | otherwise = acc
      tvs' = foldl' step tvs eqs
  in if sizeVarSet tvs' == sizeVarSet tvs
       then tvs
       else closeEqActive tvs' eqs

-- | Check that a type parameter @param_tv@ of a recursive algebraic datatype
-- @tc@ never occurs in a non-strictly-positive position (to the left of an
-- arrow, in a binder kind, in a constraint @theta@, or in a non-positive
-- container) in any constructor of @tc@.
paramPositiveInTyCon :: FamInstEnvs -> NameSet -> TyCon -> Var -> Bool
paramPositiveInTyCon fam_envs rec_tcs tc param_tv =
  all check_con (tyConDataCons tc)
  where
    tc_tvs = tyConTyVars tc
    check_con dc =
      let (univ_tvs, _, eq_spec, theta, orig_args, _) = dataConFullSig dc
          inst = substTyWithUnchecked univ_tvs (mkTyVarTys tc_tvs)
          eqs = [ (inst (mkTyVarTy lhs), inst rhs)
                | spec <- eq_spec, let (lhs, rhs) = eqSpecPair spec ]
          active = closeEqActive (unitVarSet param_tv) eqs
          dc_theta = map (normaliseField fam_envs . inst) theta
          fields = map (normaliseField fam_envs . inst . scaledThing) orig_args
      in all (\t -> isEmptyVarSet (tyCoVarsOfType t `intersectVarSet` active)) dc_theta
           && all (pos_in emptyNameSet active) fields

    pos_in seen active ty0
      | isEmptyVarSet (tyCoVarsOfType ty0 `intersectVarSet` active) = True
      | otherwise = case coreFullView ty0 of
          TyVarTy _ -> True
          FunTy _ _ _ a b ->
            isEmptyVarSet (tyCoVarsOfType a `intersectVarSet` active)
              && pos_in seen active b
          DepFunTy _ bndr b ->
            isEmptyVarSet (tyCoVarsOfType (varType bndr) `intersectVarSet` active)
              && isEmptyVarSet (tyCoVarsOfType (idMult bndr) `intersectVarSet` active)
              && pos_in seen active b
          ForAllTy _ bndr b ->
            isEmptyVarSet (tyCoVarsOfType (binderType bndr) `intersectVarSet` active)
              && pos_in seen (delVarSet active (binderVar bndr)) b
          ExistsTy _ tv b ->
            isEmptyVarSet (tyCoVarsOfType (varType tv) `intersectVarSet` active)
              && pos_in seen (delVarSet active tv) b
          DepDictTy d b ->
            isEmptyVarSet (tyCoVarsOfType (varType d) `intersectVarSet` active)
              && pos_in seen active b
          CastTy t _ -> pos_in seen active t
          app@(AppTy {})
            | (fun, args) <- splitAppTys app
            , Just _ <- getTyVar_maybe fun
            -> all (\a -> isEmptyVarSet (tyCoVarsOfType a `intersectVarSet` active)
                          || isJust (getTyVar_maybe (coreFullView a))) args
          TyConApp tc' args
            | isPromotedDataCon tc'
            -> all (pos_in seen active) args
            | tyConName tc' `elemNameSet` rec_tcs || tyConName tc' `elemNameSet` seen
            -> all (pos_in seen active) args
            | isAlgDataTyCon tc'
            , let tc'_tvs = tyConTyVars tc'
            , equalLength args tc'_tvs
            -> all (pos_in seen active) args &&
               let sub_active = mkVarSet
                     [ tv | (tv, arg) <- zip tc'_tvs args
                          , not (isEmptyVarSet (tyCoVarsOfType arg `intersectVarSet` active)) ]
                   seen' = extendNameSet seen (tyConName tc')
                   check_sub dc' =
                     let (u_tvs, _, eqs', th', o_args, _) = dataConFullSig dc'
                         inst' = substTyWithUnchecked u_tvs (mkTyVarTys tc'_tvs)
                         eq_prs = [ (inst' (mkTyVarTy l), inst' r)
                                  | s <- eqs', let (l, r) = eqSpecPair s ]
                         dc_act = closeEqActive sub_active eq_prs
                         th_norm = map (normaliseField fam_envs . inst') th'
                         fs_norm = map (normaliseField fam_envs . inst' . scaledThing) o_args
                     in all (\t -> isEmptyVarSet (tyCoVarsOfType t `intersectVarSet` dc_act)) th_norm
                          && all (pos_in seen' dc_act) fs_norm
               in isEmptyVarSet sub_active || all check_sub (tyConDataCons tc')
          _ -> False

-- | Check whether @arg@ is a family-free, first-order generative type that
-- occurs as a strict structural subterm of one of the constructor's GADT
-- @eq_spec@ right-hand sides reached strictly through generative non-family,
-- non-recursive constructors.
-- See Note [Positivity through type families and indices].
isStrictGenerativeEqSpecSubterm :: FamInstEnvs -> NameSet -> VarSet -> [Type] -> Type -> Bool
isStrictGenerativeEqSpecSubterm fam_envs rec_tcs risky_tvs eq_rhss arg0 =
  let arg_norm
        | any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType (expandTypeSynonyms arg0)))
        = normaliseField fam_envs arg0
        | otherwise
        = expandTypeSynonyms arg0
      arg_risky = tyCoVarsOfType arg_norm `intersectVarSet` risky_tvs
  in not (null eq_rhss)
       && not (isEmptyVarSet arg_risky)
       && not (any (hasHigherKinded . tyVarKind) (nonDetEltsUniqSet arg_risky))
       && is_gen_arg arg_norm
       && any (strict_subterm arg_norm) eq_rhss
  where
    is_gen_arg ty = case coreFullView ty of
      TyVarTy _ -> True
      TyConApp tc args
        | isAlgDataTyCon tc || isPromotedDataCon tc
        , not (tyConName tc `elemNameSet` rec_tcs)
        -> all is_gen_arg args
        | otherwise -> False
      FunTy _ _ _ a b -> is_gen_arg a && is_gen_arg b
      LitTy _ -> True
      _ -> False

    strict_subterm needle rhs = case coreFullView (expandTypeSynonyms rhs) of
      TyConApp tc args
        | isAlgDataTyCon tc || isPromotedDataCon tc
        , not (tyConName tc `elemNameSet` rec_tcs)
        -> any (subterm needle) args
      FunTy _ _ _ a b -> subterm needle a || subterm needle b
      _ -> False

    subterm needle ty =
      let ty' = expandTypeSynonyms ty
      in ty' `eqType` needle || strict_subterm needle ty'

-- | Check that no 'TyCon' in 'initial_rec_tcs' occurs to the left of an arrow,
-- inside a binder kind, under a type family, or in a non-strictly-positive
-- container argument; and that no variable in @initial_risky_tvs@ occurs there
-- either. A risky variable in a strictly positive position is harmless.
-- See Note [Positivity through type families and indices].
strictlyPositiveInSet :: PosFamEnv -> FamReachCache -> FamInstEnvs -> NameEnv Bool -> NameSet
                      -> NameSet -> VarSet -> VarSet -> [Type] -> Type -> Bool
strictlyPositiveInSet pos_env fam_cache fam_envs scc_eq_specs_clean safe_kinds
                      initial_rec_tcs initial_pos_tvs initial_risky_tvs initial_eq_rhss ty_in =
  go True initial_rec_tcs initial_pos_tvs initial_risky_tvs initial_eq_rhss ty_in
  where
    kindHolds k = fst (kindHoldsTypesState safe_kinds k)
    hasFamily ty =
      any isFamilyTyCon (nonDetEltsUniqSet (tyConsOfType (expandTypeSynonyms ty)))

    -- No occurrence: no variable that carries a recursive TyCon, and no
    -- recursive TyCon (also behind a family).
    no_occ rec_tcs pos_tvs ty
      | isEmptyVarSet (tyCoVarsOfType ty `intersectVarSet` pos_tvs)
      = not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty)
      | hasFamily ty
      = let ty' = normaliseField fam_envs ty
        in isEmptyVarSet (tyCoVarsOfType ty' `intersectVarSet` pos_tvs)
             && not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty')
      | otherwise = False

    -- Nothing that can become an occurrence: also no risky variable. A
    -- position that is not strictly positive needs this.
    no_risk rec_tcs pos_tvs risky_tvs ty =
      let fvs = tyCoVarsOfType ty
          hit_var = not (isEmptyVarSet (fvs `intersectVarSet` pos_tvs))
                      || not (isEmptyVarSet (fvs `intersectVarSet` risky_tvs))
      in if not hit_var
           then not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty)
           else if hasFamily ty
                  then let ty' = normaliseField fam_envs ty
                           fvs' = tyCoVarsOfType ty'
                       in isEmptyVarSet (fvs' `intersectVarSet` pos_tvs)
                            && isEmptyVarSet (fvs' `intersectVarSet` risky_tvs)
                            && not (mentionsTyConsWith pos_env fam_cache fam_envs rec_tcs ty')
                  else False

    safeAppArg rec_tcs pos_tvs risky_tvs arg
      | no_risk rec_tcs pos_tvs risky_tvs arg = True
      | no_occ rec_tcs pos_tvs arg
      , let arg' = whnfField fam_envs arg
      , Just tv <- getTyVar_maybe (coreFullView arg')
      , not (hasHigherKinded (tyVarKind tv))
      = True
      | otherwise = False

    eqSpecsSafe same_rec rec_tcs pos_tvs tc
      | same_rec
      , isEmptyVarSet pos_tvs
      , Just ok <- lookupNameEnv scc_eq_specs_clean (tyConName tc)
      = ok
      | otherwise
      = all (\dc -> let (univ_tvs, _, _, _, _, _) = dataConFullSig dc
                        outer_pos = delVarSetList pos_tvs univ_tvs
                    in all (no_occ rec_tcs outer_pos . expandTypeSynonyms) (dataConEqSpecPreds dc))
            (tyConDataCons tc)

    go same_rec rec_tcs pos_tvs risky_tvs eq_rhss ty0
      | no_risk rec_tcs pos_tvs risky_tvs ty0 = True
      | otherwise = case coreFullView ty0 of
          TyVarTy _ -> True
          FunTy _ _ _ a b ->
            no_risk rec_tcs pos_tvs risky_tvs a && go same_rec rec_tcs pos_tvs risky_tvs eq_rhss b
          DepFunTy _ bndr b ->
            no_risk rec_tcs pos_tvs risky_tvs (varType bndr)
              && no_risk rec_tcs pos_tvs risky_tvs (idMult bndr)
              && go same_rec rec_tcs pos_tvs risky_tvs eq_rhss b
          ForAllTy _ bndr b ->
            let tv = binderVar bndr
                eq_rhss' = filter (not . elemVarSet tv . tyCoVarsOfType) eq_rhss
            in no_risk rec_tcs pos_tvs risky_tvs (binderType bndr)
                 && go same_rec rec_tcs (delVarSet pos_tvs tv) (delVarSet risky_tvs tv) eq_rhss' b
          ExistsTy _ tv b ->
            let risky_tvs'
                  | kindHolds (varType tv) = extendVarSet risky_tvs tv
                  | otherwise              = delVarSet risky_tvs tv
                eq_rhss' = filter (not . elemVarSet tv . tyCoVarsOfType) eq_rhss
            in no_risk rec_tcs pos_tvs risky_tvs (varType tv)
                 && go same_rec rec_tcs (delVarSet pos_tvs tv) risky_tvs' eq_rhss' b
          DepDictTy d b ->
            no_risk rec_tcs pos_tvs risky_tvs (varType d) && go same_rec rec_tcs pos_tvs risky_tvs eq_rhss b
          CastTy t _ -> go same_rec rec_tcs pos_tvs risky_tvs eq_rhss t
          app@(AppTy {})
            -- An application of a variable in a strictly positive position
            -- is fine when its arguments carry no recursive occurrence and no
            -- compound or higher-kinded risky variable. When the head itself
            -- carries a recursive TyCon (from a higher-order container), no
            -- argument may carry a risky variable either.
            | (fun, args) <- splitAppTys app
            -> case coreFullView fun of
                 TyVarTy _ ->
                   if no_occ rec_tcs pos_tvs fun
                     then all (safeAppArg rec_tcs pos_tvs risky_tvs) args
                     else all (no_risk rec_tcs pos_tvs risky_tvs) args
                 TyConApp tc _ | isFamilyTyCon tc ->
                   let ty1 = normaliseField fam_envs app
                   in not (ty1 `eqType` app) && go same_rec rec_tcs pos_tvs risky_tvs eq_rhss ty1
                 _ -> False
          TyConApp tc _
            | isFamilyTyCon tc
            -> let ty1 = normaliseField fam_envs ty0
               in not (ty1 `eqType` ty0) && go same_rec rec_tcs pos_tvs risky_tvs eq_rhss ty1
          TyConApp tc args
            | isPromotedDataCon tc
            -> all (go same_rec rec_tcs pos_tvs risky_tvs eq_rhss) args
            | isAlgDataTyCon tc
            , let tc_tvs = tyConTyVars tc
            , eqSpecsSafe same_rec rec_tcs pos_tvs tc
            -> if tyConName tc `elemNameSet` rec_tcs
                 then length args <= length tc_tvs &&
                      all (\(tv, arg) ->
                        no_risk rec_tcs pos_tvs risky_tvs arg
                          || whnfField fam_envs arg `eqType` mkTyVarTy tv
                          || (no_occ rec_tcs pos_tvs arg
                              && (paramPositiveInTyCon fam_envs rec_tcs tc tv
                                  || isStrictGenerativeEqSpecSubterm fam_envs rec_tcs risky_tvs eq_rhss arg)))
                          (zip tc_tvs args)
                 else equalLength args tc_tvs &&
                      all (go same_rec rec_tcs pos_tvs risky_tvs eq_rhss) args &&
                      let active_pos = mkVarSet
                            [ tv | (tv, arg) <- zip tc_tvs args
                                 , not (safeAppArg rec_tcs pos_tvs risky_tvs arg) ]
                          active_risky = mkVarSet
                            [ tv | (tv, arg) <- zip tc_tvs args
                                 , safeAppArg rec_tcs pos_tvs risky_tvs arg
                                 , not (no_risk rec_tcs pos_tvs risky_tvs arg) ]
                          rec_tcs' = extendNameSet rec_tcs (tyConName tc)
                          check_dc dc =
                            let (univ_tvs, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
                                inst = substTyWithUnchecked univ_tvs (mkTyVarTys tc_tvs)
                                eqs = [ (inst (mkTyVarTy lhs), inst rhs)
                                      | spec <- eq_spec, let (lhs, rhs) = eqSpecPair spec ]
                                dc_eq_rhss = map (expandTypeSynonyms . snd) eqs
                                dc_pos0 = closeEqActive active_pos eqs
                                dc_risky0 = closeEqActive active_risky eqs `minusVarSet` dc_pos0
                                dc_theta = map inst theta
                                fields = map (inst . scaledThing) orig_args
                                ex_risky = mkVarSet
                                  [ tv | tv <- ex_tvs, kindHolds (inst (tyVarKind tv)) ]
                                is_container_eq_field ty = case coreFullView ty of
                                  TyConApp hd _ -> not (tyConName hd `elemNameSet` rec_tcs')
                                  _             -> False
                                dc_ex_pos
                                  | isEmptyVarSet ex_risky = emptyVarSet
                                  | otherwise = mkVarSet
                                      [ tv
                                      | raw_field <- fields
                                      , not (isEmptyVarSet (tyCoVarsOfType raw_field `intersectVarSet` ex_risky))
                                      , let field = if hasFamily raw_field
                                                      then normaliseField fam_envs raw_field
                                                      else raw_field
                                      , is_container_eq_field field
                                      , not (no_occ rec_tcs' dc_pos0 field)
                                      , tv <- ex_tvs
                                      , tv `elemVarSet` ex_risky
                                      , tv `elemVarSet` tyCoVarsOfType field
                                      ]
                                dc_pos = dc_pos0 `unionVarSet` dc_ex_pos
                                dc_risky = dc_risky0 `minusVarSet` dc_pos
                            in all (no_risk rec_tcs' dc_pos dc_risky) dc_theta
                                 && all (go False rec_tcs' dc_pos dc_risky dc_eq_rhss) fields
                      in (isEmptyVarSet active_pos && isEmptyVarSet active_risky) ||
                         all check_dc (tyConDataCons tc)
          _ -> False
