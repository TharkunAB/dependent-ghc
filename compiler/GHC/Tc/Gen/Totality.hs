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
  , unsafeCoercePrimIdKey, unsafeEqualityProofIdKey, withDictClassKey
  , cONSTRAINTTyConKey, tYPETyConKey )
import GHC.Builtin.PrimOps (primOpOkForSpeculation)
import GHC.Builtin.WiredIn.Types
  ( consDataConName, listTyConName, nilDataConName, tupleDataCon, tupleTyCon )
import GHC.Core
  ( Alt (..), AltCon (..), Bind (..), CoreArg, CoreExpr, CoreProgram, Expr (..)
  , bindersOfBinds, collectArgs, flattenBinds, isNativeIndexDataAlt, isValArg
  , mkApps, mkLams, splitNativeIndexedDataAlt )
import GHC.Core.Class (Class, classAllSelIds, classKey, classTyCon)
import GHC.Core.Coercion (coercionLKind, coercionRKind)
import GHC.Core.Coercion.Axiom (CoAxBranch, coAxBranchRHS, coAxiomBranches, fromBranches)
import GHC.Core.ConLike (ConLike (..))
import GHC.Core.DataCon
  ( DataCon, dataConExTyCoVars, dataConFullSig, dataConHasLateEvidence, dataConName
  , dataConRepArgTys, dataConRepArity, dataConTyCon, eqSpecPair, eqSpecPreds )
import GHC.Core.FamInstEnv (FamInstEnvs, normaliseTypeWithFuel)
import GHC.Core.FVs (exprFreeIds, exprFreeVars, exprSomeFreeVarsList, exprsFreeVars)
import GHC.Core.Multiplicity (scaledThing)
import GHC.Core.Predicate (Pred (..), classifyPredType, getClassPredTys_maybe, isDictTy, isEqualityClass)
import GHC.Core.Reduction (reductionReducedType)
import GHC.Core.Rules (RuleEnv (..), emptyRuleEnv, getRules)
import GHC.Core.Rules.Trust (bootRuleUnit, trustedClosedRule)
import GHC.Core.SimpleOpt (SimpleOpts, simpleOptExpr)
import GHC.Core.Subst (extendSubstList, mkEmptySubst, substExprSC)
import GHC.Core.Utils (exprType)
import GHC.Core.Dependent (hasExistentialExpr, hasNativeDependentExpr)
import GHC.Core.TyCo.Compare (eqType)
import GHC.Core.TyCo.FVs (tyCoVarsOfType, tyCoVarsOfTypes, tyConsOfType)
import GHC.Core.TyCo.Rep (Coercion, Kind, Type (..))
import GHC.Core.TyCo.Subst (extendSubstInScopeSetFromSource)
import GHC.Core.TyCon
  ( TyCon
  , closedFamilyTyConCoAxiom_maybe
  , isAbstractTyCon
  , isAlgTyCon
  , isClassTyCon
  , isFamilyTyCon
  , isNewTyCon
  , isTypeSynonymTyCon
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
import GHC.Data.Bag (bagToList, filterBag)
import GHC.Data.Graph.Directed
  ( Node (..)
  , SCC (..)
  , flattenSCC
  , stronglyConnCompFromEdgedVerticesUniq
  )
import GHC.Data.OrdList (fromOL)
import GHC.Driver.Config (initSimpleOpts)
import GHC.Driver.Config.Diagnostic (initDiagOpts)
import GHC.Driver.DynFlags
  ( DumpFlag (Opt_D_dump_totality)
  , DynFlags
  , GeneralFlag (Opt_EnableRewriteRules, Opt_Hpc, Opt_WriteTotality)
  , WarningFlag (..)
  , gopt
  , gopt_unset
  , initPromotionTickContext
  , wopt
  , wopt_set
  )
import GHC.Driver.Env (HscEnv (..), hscEPS, hscUpdateFlags, hsc_home_unit, hsc_unit_env, hsc_units, hugRulesBelow)
import GHC.Hs
import GHC.HsToCore.Binds (dsEvBinds, dsTopLHsBinds)
import GHC.HsToCore.Errors.Types (DsMessage (..), ExhaustivityCheckType (..))
import GHC.HsToCore.Monad (initDs)
import GHC.HsToCore.Pmc.Ppr (pprUncovered)
import GHC.HsToCore.Pmc.Utils (exhaustive)
import GHC.HsToCore.Types (DsGblEnv (..))
import GHC.Tc.Gen.SourceTable (sourceRuleOwners)
import GHC.Tc.Gen.SizeChange
  ( SctVerdict (..), SizeArg (..), SizePat (..), callGraph, extendedNoContextSct, extendedSct, maxSctGraphs, sizeChange )
import GHC.Tc.Types (TcGblEnv (..), tcVisibleOrphanMods)
import GHC.Tc.Types.Evidence (HsWrapper, TcEvBinds)
import GHC.Tc.Utils.Monad (updGblEnv)
import GHC.Types.Basic (DoPmc (..), Origin (..), requiresPMC)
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
  ( Id, idDetails, idInfo, idMult, idName, idType, modifyIdInfo, isClassOpId_maybe, isDFunId, isDataConWorkId_maybe
  , isDataConWrapId_maybe, isDeadEndId, isFCallId, isJoinId, isPrimOpId_maybe )
import GHC.Types.Name
  ( Name
  , getOccName
  , isDefaultMethodOcc
  , isDerivedOccName
  , isExternalName
  , nameModule_maybe
  , nameSrcSpan
  , stableNameCmp
  )
import GHC.Types.Name.Env (NameEnv, emptyNameEnv, extendNameEnvList, isEmptyNameEnv, lookupNameEnv, mkNameEnv, nonDetNameEnvElts)
import GHC.Types.Name.Ppr (mkNamePprCtx)
import GHC.Types.Name.Set (NameSet, elemNameSet, emptyNameSet, extendNameSet, extendNameSetList, isEmptyNameSet, mkNameSet, unitNameSet)
import GHC.Types.SrcLoc
  ( GenLocated (..)
  , SrcSpan (..)
  , isGeneratedSrcSpan
  , leftmost_smallest
  , srcSpanStartCol
  , srcSpanStartLine
  , unLoc
  )
import GHC.Types.Totality (ReasonKind (..), TotalityInfo (..), TotalityVerdict (..))
import GHC.Types.TyThing (TyThing (..))
import GHC.Types.TypeEnv (TypeEnv, extendTypeEnv, lookupTypeEnv)
import GHC.Types.Unique (hasKey)
import GHC.Types.Unique.DSet (uniqDSetToList)
import GHC.Types.Unique.Set (nonDetEltsUniqSet)
import GHC.Types.Var (Var, binderType, binderVar, isCoVar, isId, isInvisibleFunArg, isNonCoVarId, isTyVar, tyVarKind, varType)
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
  , mkVarSet
  , sizeVarSet
  , unionVarSet
  , unitVarSet
  )
import GHC.Unit.External (ExternalPackageState (..))
import GHC.Unit.Home (homeUnitId)
import GHC.Unit.Module (Module, mkModule, moduleName, moduleUnit, moduleUnitId)
import GHC.Unit.Module.Deps (ImportAvails (..))
import GHC.Unit.Module.Env (lookupInstalledModuleEnv)
import GHC.Unit.Types (GenWithIsBoot (..), IsBootInterface (..))
import GHC.Utils.Error (mkMsgEnvelope)
import GHC.Utils.Logger (DumpFormat (FormatText), logHasDumpFlag, putDumpFileMaybe')
import GHC.Types.Id.Info (IdDetails (..), setTotalityInfo, totalityInfo)
import GHC.Utils.Misc (equalLength)
import GHC.Utils.Panic (GhcException)
import GHC.Utils.Outputable

import Control.DeepSeq (rnf)
import Control.Exception (catch, evaluate)
import Control.Monad (mfilter)
import Data.Data (Data, cast, gmapQ, gmapT)
import Data.IORef (readIORef)
import Data.List (sortBy)
import qualified Data.List as List
import Data.Maybe (fromMaybe, isJust, isNothing, listToMaybe, mapMaybe, maybeToList)
import Data.Ord (comparing)
import qualified Data.Semigroup as Semi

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
    ('primOpOkForSpeculation'), and `unsafeEqualityProof`, `unsafeCoerce#`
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
  = Total
  | TotalAssuming ![Name]
    -- ^ Total assuming the listed TERMINATING functions terminate.
    -- Non-empty, deduplicated, sorted by 'stableNameCmp'.
  | NotTotal !TotalityReason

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

-- | The precedence of the reasons: the lowest rank is reported.
-- See Note [Advisory totality report].
reasonRank :: TotalityReason -> Int
reasonRank r = case r of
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

instance Outputable TotalityStatus where
  ppr Total              = text "total"
  ppr (TotalAssuming ns) = text "total assuming TERMINATING" <+> parens (pprWithCommas (quotes . ppr) ns)
  ppr (NotTotal r)       = text "unknown" <+> parens (ppr r)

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
  ReasonLargeElim          -> text "type-valued functions are not checked yet"
  ReasonUnsupported        -> text "the binding could not be checked"
  ReasonSourceImport       -> text "calls" <+> named <+> text "through a {-# SOURCE #-} import"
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
     incomplete-pattern diagnostic outside all binding spans.
  2. @-fhpc@ is off.
  3. Either @-fenable-rewrite-rules@ is off, or @tb@ contains no list literal
     or list comprehension ('hasListDesugarRewrite').
  4. No incomplete-pattern diagnostic overlaps @tb@'s source span.
  5. @tb@'s patterns match no pattern synonym and no constructor/TyCon covered
     by any local or imported @COMPLETE@ pragma ('usesCompletePragma').
  6. @tb@'s shared Core RHS does not reference any non-top-level helper binder
     emitted by the shared desugar pass (such as a @PatBind@ tuple scrutinee
     or shared monomorphic worker).

Any binding that fails one of these conditions falls back to private
'desugarBinding' (which clears 'ds_complete_matches' and disables rewrite
rules), preserving exact verdicts and diagnostics while skipping duplicate
desugaring and PMC for the common case.
-}

-- | Pre-desugared Core and desugarer diagnostics from the module's main
-- desugaring pass. See Note [Sharing desugaring with totality checking].
data SharedDesugar = SharedDesugar
  { sd_binds :: ![(Id, CoreExpr)]
  , sd_msgs  :: !(Messages DsMessage)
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
      want_record      = gopt Opt_WriteTotality dflags

  eps <- hscEPS hsc_env
  asserted <- readIORef (tcg_terminating tcg_env)
  required_total <- readIORef (tcg_total tcg_env)
  declared_partial <- readIORef (tcg_partial tcg_env)
  let want_total_pragmas = not (isEmptyNameSet required_total)
  home_rules <- hugRulesBelow hsc_env (homeUnitId (hsc_home_unit hsc_env))
                  (GWIB (moduleName (tcg_mod tcg_env)) NotBoot)
  let units    = hsc_units hsc_env
      rule_env = emptyRuleEnv { re_home_rules    = home_rules
                              , re_eps_rules     = eps_rule_base eps
                              , re_visible_orphs = tcVisibleOrphanMods tcg_env }
  let fam_envs      = (eps_fam_inst_env eps, tcg_fam_inst_env tcg_env)
      local_non_pos = findNonPositiveDatatypes fam_envs this_mod (tcg_tcs tcg_env)
      non_pos_tcs   = filter isUserTyCon local_non_pos

  (all_results, verdicts) <-
    if want_non_total || want_terminating || want_dump || want_record || want_total_pragmas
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
        let ev_entries =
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
            raw_entries = zip tops cores ++ ev_entries
            raw_dfuns   = mkNameEnv
              [ (idName b, ldf)
              | (_, bc) <- raw_entries
              , (b, rhs) <- bc_pairs bc
              , Just ldf <- [extractLocalDFun b rhs]
              ]
            local_dms   = mkNameEnv
              [ (idName b, ldm)
              | (_, bc) <- raw_entries
              , (b, rhs) <- bc_pairs bc
              , Just ldm <- [extractLocalDefault b rhs]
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
                  [ (b, resolveLocalDictOps ev_env raw_dfuns local_dms rhs)
                  | (b, rhs) <- bc_pairs bc
                  ]
              }
            entries     = [ (tb, resolve_bc bc) | (tb, bc) <- raw_entries ]
            local_dfuns = mkNameEnv
              [ (idName b, ldf)
              | (_, bc) <- entries
              , (b, rhs) <- bc_pairs bc
              , Just ldf <- [extractLocalDFun b rhs]
              ]
            top_set  = mkNameSet (map (tbName . fst) entries)
            universe = concatMap (\(_, bc) -> concatMap (coreTyCons . snd) (bc_pairs bc)) entries
            ctx      = ClassifyCtx
              { cc_this_mod  = this_mod
              , cc_fam_envs  = fam_envs
              , cc_non_pos   = nonPositiveTyCon fam_envs this_mod
                                 (mkNameSet (map tyConName local_non_pos)) universe
              , cc_rule_heads = untrustedRuleHeads hsc_env tcg_env
              , cc_rewritten  = \v -> any (not . trustedClosedRule units) (getRules rule_env v)
              , cc_source_import = sourceImported tcg_env
              , cc_asserted   = asserted
              , cc_certified  = \n -> case lookupTypeEnv (tcg_type_env tcg_env) n of
                  Just (AnId v) | SourceTableId {} <- idDetails v -> True
                  _                                               -> False
              , cc_ev_env      = ev_env
              , cc_local_dfuns = local_dfuns
              }
            nodes    = [ DigraphNode e (tbName tb) (bindingCallees top_set bc)
                       | e@(tb, bc) <- entries ]
            sccs     = stronglyConnCompFromEdgedVerticesUniq nodes
            status_env = foldl' (classifyUnit ctx) emptyNameEnv sccs
            results  =
              [ (tb, fromMaybe (NotTotal UnsupportedBinding) (lookupNameEnv status_env (tbName tb)))
              | tb <- tops
              ]
            dm_rhss  = mkNameEnv
              [ (idName b, rhs)
              | (_, bc) <- entries
              , (b, rhs) <- bc_pairs bc
              , isDefaultMethodOcc (getOccName (idName b))
              ]
        -- Attach verified verdicts in memory when totality checking was
        -- requested by a semantic flag or pragma (never for -ddump-totality
        -- alone) so CoreToStg can erase proven-total zero-payload proofs at
        -- -O1/-O2 without dump flags affecting code generation. Interface
        -- files only serialize verdicts when -fwrite-totality is enabled.
        -- An internal failure must not stop the compilation: the module then
        -- records no verdicts. See Note [Totality verdicts in interfaces] and
        -- Note [Erasing proven-total zero-payload proofs] in GHC.CoreToStg.
        let attach_verdicts =
              want_non_total || want_terminating || want_record || want_total_pragmas
        verdicts' <-
          if attach_verdicts && not (null results)
            then evaluate (forceVerdicts (mkNameEnv
                   [ (tbName tb, totalityInfoForBind ctx status_env local_dfuns dm_rhss (tbPolyId tb) status)
                   | (tb, status) <- results, recordsVerdict (tbPolyId tb) ]))
                 `catch` \(_ :: GhcException) -> pure emptyNameEnv
            else pure emptyNameEnv
        return (results, verdicts')
      else return ([], emptyNameEnv)

  let binding_results = filter (tbUser . fst) all_results

  let locate tb r = case (reasonCulprit r, tbOuterBind tb) of
        (Just n, Just outer) | Just (RealSrcSpan sp _) <- occurrenceSpan n outer ->
          text "at" <+> int (srcSpanStartLine sp) <> colon <> int (srcSpanStartCol sp)
        _ -> empty
      pprResult tb status = case status of
        Total            -> text "total"
        TotalAssuming ns -> text "total assuming TERMINATING"
                              <+> parens (pprWithCommas (quotes . ppr) ns)
        NotTotal r       -> text "unknown" <+> parens (ppr r <+> locate tb r)

  if want_dump
    then do
      let tc_lines =
            [ text "datatype" <+> ppr (getOccName (tyConName tc)) <> colon <+> text "non-positive"
            | tc <- non_pos_tcs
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
              (\(tb, status) acc -> case status of
                NotTotal r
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
                    Total
                      | tbName tb `elemNameSet` declared_partial ->
                          mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                            (DsTotalPragmaFailed (tbName tb)
                              (text "also carries a PARTIAL pragma"))
                            `addMessage` acc
                      | otherwise -> acc
                    TotalAssuming ns ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb)
                          (text "relies on TERMINATING"
                            <+> parens (pprWithCommas (quotes . ppr) ns)))
                        `addMessage` acc
                    NotTotal r ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsTotalPragmaFailed (tbName tb) (ppr r <+> locate tb r))
                        `addMessage` acc
                  else acc)
              non_total_msgs
              binding_results
        | otherwise = non_total_msgs

      all_msgs
        | want_terminating =
            foldr
              (\(tb, status) acc -> case status of
                TotalAssuming ns ->
                  mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                    (DsAssumedTermination (tbName tb) ns)
                    `addMessage` acc
                NotTotal _
                  | tbName tb `elemNameSet` asserted ->
                      mkMsgEnvelope diag_opts (tbSpan tb) name_ppr_ctx
                        (DsAssumedTermination (tbName tb) [tbName tb])
                        `addMessage` acc
                _ -> acc)
              total_pragma_msgs
              binding_results
        | otherwise = total_pragma_msgs

  return (all_msgs, verdicts)
  where
    isUserTyCon tc =
      let nm = tyConName tc
      in not (isDerivedOccName (getOccName nm)) && not (isGeneratedSrcSpan (nameSrcSpan nm))

{- Note [Totality verdicts in interfaces]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
Under -fwrite-totality, a module records the verdict of each of its
top-level bindings in the interface, so that an importing module can use
it. The flag is off by default, also under -XDependentTypes: the check
desugars each binding a second time, which costs too much for every
module. It can become the default under -XDependentTypes when the check
shares the desugaring of the module. hs-boot and hsig files record
nothing.

The verdict is the 'TotalityInfo' field of the IdInfo of the binder
('totalityInfoForBind'). The desugarer sets it on the top-level binders, and
'trimId' and 'tidyTopIdInfo' in GHC.Iface.Tidy keep it, also at -O0. A
typecheck-only module copies it into its type environment
('copyTotalityVerdicts'). The interface stores it in the field
'ifIdTotality' of 'IfaceId'. Dictionary functions record per-field verdicts
('TotalityDFun') and default methods record their verdict and dictionary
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
verdictOf Total              = VerdictTotal
verdictOf (TotalAssuming ns) =
  VerdictTotalAssuming (filter isExternalName ns)
verdictOf (NotTotal r)       =
  VerdictNotTotal (reasonKind r) (mfilter isExternalName (recordedCulprit r))

-- | The verdict to record for a classified external binding.
-- See Note [Totality verdicts in interfaces] and
-- Note [Totality of class instances and methods].
totalityInfoForBind
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFun
  -> NameEnv CoreExpr
  -> Id
  -> TotalityStatus
  -> TotalityInfo
totalityInfoForBind ctx status_env local_dfuns dm_rhss v status
  | isDFunId v = dfunTotalityInfo ctx status_env local_dfuns v status
  | isDefaultMethodOcc (getOccName (idName v)) =
      let sels = lookupNameEnv dm_rhss (idName v) >>= defaultMethodSelections
      in TotalityDefault (verdictOf status) sels
  | otherwise = TotalityFun (verdictOf status)

-- | Compute per-field verdicts for a dictionary function.
-- See Note [Totality of class instances and methods].
dfunTotalityInfo
  :: ClassifyCtx
  -> NameEnv TotalityStatus
  -> NameEnv LocalDFun
  -> Id
  -> TotalityStatus
  -> TotalityInfo
dfunTotalityInfo ctx status_env local_dfuns dfun status =
  case lookupNameEnv local_dfuns (idName dfun) of
    Nothing  -> TotalityFun (verdictOf status)
    Just ldf -> case status of
      Total -> TotalityDFun (replicate (length (ldf_fields ldf)) VerdictTotal)
      NotTotal r | isDFunOwnFailure r ->
        TotalityDFun (replicate (length (ldf_fields ldf)) (verdictOf status))
      _ -> TotalityDFun (map (fieldVerdict ldf) (ldf_fields ldf))
  where
    isDFunOwnFailure r = case r of
      MissingCases {}      -> True
      NonPositiveType {}   -> True
      EscapingRecursion {} -> True
      NoDecrease {}        -> True
      TooManyGraphs        -> True
      RuleHead             -> True
      UnsupportedBinding   -> True
      _                    -> False

    fieldVerdict ldf field =
      let own = filter isId (ldf_bndrs ldf)
          nd  = NodeDef
                  { nd_var   = dfun
                  , nd_body  = field
                  , nd_env   = WalkEnv
                      { we_self       = dfun
                      , we_pats       = map SizeVar own
                      , we_aliases    = emptyVarEnv
                      , we_dict_exprs = emptyVarEnv
                      , we_known      = emptyVarEnv
                      , we_ho_funs    = emptyVarEnv
                      , we_ho_vals    = emptyVarEnv
                      , we_nodes      = emptyVarEnv
                      , we_checked    = True
                      , we_bound      = mkVarSet own
                      }
                  , nd_extra       = []
                  , nd_asserted_by = Nothing
                  }
          out = walkNode ctx status_env emptyNameEnv nd
      in if not (null (wo_defs out))
           then verdictOf status
           else case wo_bad out of
             rs@(_ : _) ->
               verdictOf (NotTotal (List.minimumBy (comparing reasonRank) rs))
             [] -> case nubSortNames (wo_assumed out) of
               [] -> VerdictTotal
               ns -> VerdictTotalAssuming (filter isExternalName ns)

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
-- @build@ at @-O1@/@-O2@. See Note [Advisory totality report].
enablePmcFlags :: DynFlags -> DynFlags
enablePmcFlags dflags =
  foldl' wopt_set (gopt_unset (gopt_unset dflags Opt_Hpc) Opt_EnableRewriteRules)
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
      | not shared_usable
        || hasSkipPmcMatch outer
        || (rewrite_rules && hasListDesugarRewrite outer)
        || usesCompletePragma complete_names outer
      -> Nothing
      | otherwise -> case lookupNameEnv sd_pair_env (tbName tb) of
          Just (b, rhs)
            | all (\v -> not (idName v `elemNameSet` sd_extra_set))
                  (exprSomeFreeVarsList isId rhs) ->
                Just BindingCore
                  { bc_coverage = Nothing
                  , bc_checked  = allMatchesChecked pmc_dflags outer
                  , bc_pairs    = [(b, totalitySimpleOpt opts rhs)]
                  }
          _ -> Nothing
  where
    rewrite_rules = gopt Opt_EnableRewriteRules dflags
    all_ms        = bagToList (getMessages (sd_msgs sd))
    has_err       = any isIntrinsicErrorMessage all_ms
    has_inc       = any (isJust . incompleteReason . errMsgDiagnostic) all_ms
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

-- | Does the binding contain a generated match group marked @SkipPmc@ that
-- must be rewritten by 'enableDepMatchPmc' during private totality desugaring?
hasSkipPmcMatch :: LHsBind GhcTc -> Bool
hasSkipPmcMatch = go
  where
    go :: Data a => a -> Bool
    go node
      | Just mg <- cast node :: Maybe MatchGroupTc =
          case mg_origin mg of
            Generated _ SkipPmc -> True
            _                   -> False
      | hasNoExpr node = False
      | otherwise = or (gmapQ go node)

-- | Collect all constructor and result TyCon names referenced by @COMPLETE@
-- pragmas in scope.
completeMatchNames :: CompleteMatches -> NameSet
completeMatchNames cms = mkNameSet $ concat
  [ uniqDSetToList (cmConLikes cm) ++ maybeToList (cmResultTyCon cm)
  | cm <- cms
  ]

-- | Does the binding match any pattern synonym, constructor, list, tuple, sum,
-- literal, view, or splice pattern that could interact with an in-scope
-- @COMPLETE@ pragma?
usesCompletePragma :: NameSet -> LHsBind GhcTc -> Bool
usesCompletePragma complete_names = go
  where
    go :: Data a => a -> Bool
    go node
      | Just pat <- cast node :: Maybe (Pat GhcTc) =
          patUsesComplete pat || or (gmapQ go node)
      | hasNoExpr node = False
      | otherwise = or (gmapQ go node)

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

-- | Does the binding contain a list literal or list comprehension whose
-- desugaring changes when @-fenable-rewrite-rules@ is active?
hasListDesugarRewrite :: LHsBind GhcTc -> Bool
hasListDesugarRewrite = go
  where
    go :: Data a => a -> Bool
    go node
      | Just expr <- cast node :: Maybe (HsExpr GhcTc) = case expr of
          ExplicitList {} -> True
          HsDo _ ListComp _ -> True
          _ -> or (gmapQ go node)
      | hasNoExpr node = False
      | otherwise = or (gmapQ go node)

-- | Simplify non-dependent Core with the simple optimiser while preserving
-- native dependent and existential expressions unchanged.
totalitySimpleOpt :: SimpleOpts -> CoreExpr -> CoreExpr
totalitySimpleOpt opts e
  | hasExistentialExpr e || hasNativeDependentExpr e = e
  | otherwise                                        = simpleOptExpr opts e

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
      updGblEnv (\env -> env { ds_complete_matches = [] }) (dsTopLHsBinds [outer])
    let dflags   = hsc_dflags pmc_hsc_env
        opts     = initSimpleOpts dflags
        all_ms   = bagToList (getMessages msgs)
        has_err  = any isIntrinsicErrorMessage all_ms
        coverage = listToMaybe (mapMaybe (incompleteReason . errMsgDiagnostic) all_ms)
    pure $ case mb_res of
      Just core | not has_err ->
        BindingCore
          { bc_coverage = coverage
          , bc_checked  = isNothing coverage && allMatchesChecked dflags outer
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
     * A dictionary function records 'TotalityDFun' with one verdict per
       dictionary field (superclasses, then methods). Direct method selection
       @op ($f ...)@ checks only the selected field, while passing a
       dictionary as a whole checks every field of the dictionary.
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
  { ldf_cls    :: !Class
  , ldf_bndrs  :: ![Var]
  , ldf_fields :: ![CoreExpr]
  }

-- | Structural view of a local default method binding.
-- See Note [Totality of class instances and methods].
data LocalDefault = LocalDefault
  { ldm_bndrs :: ![Var]
  , ldm_body  :: !CoreExpr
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

-- | Extract the class, binders, and field expressions of a local dictionary
-- function. Handles both data-constructor dictionaries and newtype
-- single-field dictionaries.
extractLocalDFun :: Id -> CoreExpr -> Maybe LocalDFun
extractLocalDFun dfun rhs
  | isDFunId dfun
  , Just (cls, _) <- getClassPredTys_maybe (dfunHead (idType dfun))
  = let (_, bndrs, body) = splitNodeRhs rhs
        sels = classAllSelIds cls
        tc   = classTyCon cls
        mb_fields = case tyConSingleDataCon_maybe tc of
          Just dc
            | (Var con, args) <- collectArgs (stripCasts body)
            , dataConOf con == Just dc
            , let val_args = filter isValArg args
            , equalLength val_args sels
            -> Just val_args
          _ | isNewTyCon tc
            , [_] <- sels
            -> Just [body]
            | otherwise -> Nothing
    in fmap (LocalDFun cls bndrs) mb_fields
  | otherwise = Nothing

-- | Extract the type binders, class dictionary binder, and body of a local
-- default method.
extractLocalDefault :: Id -> CoreExpr -> Maybe LocalDefault
extractLocalDefault dm rhs
  | isDefaultMethodOcc (getOccName (idName dm))
  , let (_, bndrs, body) = splitNodeRhs rhs
  , (ty_bndrs, d_bndr : rest_bndrs) <- break isNonCoVarId bndrs
  , isJust (getClassPredTys_maybe (idType d_bndr))
  = Just (LocalDefault (ty_bndrs ++ [d_bndr]) (mkLams rest_bndrs body))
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

-- | Capture-safe Core substitution for a list of binder/argument pairs.
-- Returns 'Nothing' if any pair has a mismatched binder/argument kind.
substCoreArgsMaybe :: [(Var, CoreArg)] -> CoreExpr -> Maybe CoreExpr
substCoreArgsMaybe pairs body
  | null pairs = Just body
  | all validPair pairs =
      let in_scope = mkInScopeSet (exprFreeVars body `unionVarSet` exprsFreeVars (map snd pairs))
      in Just (substExprSC (extendSubstList (mkEmptySubst in_scope) pairs) body)
  | otherwise = Nothing
  where
    validPair (v, Type _)     = isTyVar v
    validPair (v, Coercion _) = isCoVar v
    validPair (v, _)          = isNonCoVarId v

-- | Match a resolved dictionary expression against a local dictionary function
-- (optionally requiring a specific class).
matchLocalDFun :: NameEnv LocalDFun -> Maybe Class -> CoreExpr -> Maybe (LocalDFun, [CoreArg])
matchLocalDFun local_dfuns mb_cls expr = case collectArgs (stripCasts expr) of
  (Var df, args)
    | Just ldf <- lookupNameEnv local_dfuns (idName df)
    , maybe True (== ldf_cls ldf) mb_cls
    -> Just (ldf, args)
  _ -> Nothing

-- | Expand a dictionary expression through local and top-level dictionary
-- bindings and superclass selections to reach a local dictionary function.
resolveLocalDictExpr :: Int -> VarEnv CoreExpr -> NameEnv LocalDFun -> CoreExpr -> Maybe CoreExpr
resolveLocalDictExpr 0 _ _ _ = Nothing
resolveLocalDictExpr fuel denv local_dfuns expr = case collectArgs (stripCasts expr) of
  (Var df, args)
    | isJust (lookupNameEnv local_dfuns (idName df))
    -> Just (mkApps (Var df) args)
  (Var sel, args)
    | Just cls <- isClassOpId_maybe sel
    , classKey cls /= withDictClassKey
    , Just sel_idx <- List.elemIndex sel (classAllSelIds cls)
    , [inner_d] <- filter isValArg args
    , Just inner_res <- resolveLocalDictExpr (fuel - 1) denv local_dfuns inner_d
    , Just (ldf, dfun_args) <- matchLocalDFun local_dfuns (Just cls) inner_res
    , equalLength (ldf_bndrs ldf) dfun_args
    , Just field <- listToMaybe (drop sel_idx (ldf_fields ldf))
    , Just field' <- substCoreArgsMaybe (zip (ldf_bndrs ldf) dfun_args) field
    -> resolveLocalDictExpr (fuel - 1) denv local_dfuns field'
  (Var x, args)
    | Just rhs <- lookupVarEnv denv x
    -> resolveLocalDictExpr (fuel - 1) denv local_dfuns (mkApps rhs args)
  _ -> Nothing

-- | De-virtualize local class method selections and local default method
-- instantiations on local dictionary functions.
-- See Note [Totality of class instances and methods].
resolveLocalDictOps
  :: VarEnv CoreExpr
  -> NameEnv LocalDFun
  -> NameEnv LocalDefault
  -> CoreExpr
  -> CoreExpr
resolveLocalDictOps ev_env local_dfuns local_dms = go 16 ev_env
  where
    go :: Int -> VarEnv CoreExpr -> CoreExpr -> CoreExpr
    go 0 _ expr = expr
    go fuel denv expr = case expr of
      App {} ->
        let (f, args) = collectArgs expr
            args' = map (go fuel denv) args
        in case stripCasts f of
          Var v
            -- Class selector applied to a local dictionary function.
            | Just cls <- isClassOpId_maybe v
            , classKey cls /= withDictClassKey
            , Just sel_idx <- List.elemIndex v (classAllSelIds cls)
            , (_, d : post_args) <- break isValArg args'
            , Just resolved <- resolveLocalDictExpr fuel denv local_dfuns d
            , Just (ldf, dfun_args) <- matchLocalDFun local_dfuns (Just cls) resolved
            , equalLength (ldf_bndrs ldf) dfun_args
            , Just field <- listToMaybe (drop sel_idx (ldf_fields ldf))
            , Just field' <- substCoreArgsMaybe (zip (ldf_bndrs ldf) dfun_args) field
            -> go (fuel - 1) denv (mkApps field' post_args)

            -- Local default method applied to a local dictionary function.
            | Just ldm <- lookupNameEnv local_dms (idName v)
            , length args' >= length (ldm_bndrs ldm)
            , let (dm_args, rest_args) = splitAt (length (ldm_bndrs ldm)) args'
            , Just d <- listToMaybe (reverse dm_args)
            , Just resolved <- resolveLocalDictExpr fuel denv local_dfuns d
            , isJust (matchLocalDFun local_dfuns Nothing resolved)
            , let dm_args' = init dm_args ++ [resolved]
            , Just body' <- substCoreArgsMaybe (zip (ldm_bndrs ldm) dm_args') (ldm_body ldm)
            -> go (fuel - 1) denv (mkApps body' rest_args)

          _ -> mkApps (go fuel denv f) args'

      Let (NonRec b rhs) body ->
        let rhs' = go fuel denv rhs
            denv'
              | isDictTy (idType b) = extendVarEnv denv b rhs'
              | otherwise           = delVarEnv denv b
            body' = go fuel denv' body
        in if isDictTy (idType b)
             then if not (b `elemVarSet` exprFreeIds body')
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

-- | Does the typechecked binding already contain an explicit call to
-- @patError@ (for example from an open runtime @Type@ case without a
-- catch-all)?
-- See Note [Coverage checking of generated dependent matches].
hasExplicitPatError :: LHsBind GhcTc -> Bool
hasExplicitPatError = go
  where
    go :: Data a => a -> Bool
    go node
      | Just (HsVar _ (L _ v)) <- cast node :: Maybe (HsExpr GhcTc)
      , v `hasKey` patErrorIdKey = True
      | hasNoExpr node = False
      | otherwise = or (gmapQ go node)

-- | Did the coverage check verify exhaustiveness on every match of the
-- binding, with no explicit @patError@ call already in the AST?
-- See Note [Advisory totality report] and
-- Note [Coverage checking of generated dependent matches].
allMatchesChecked :: DynFlags -> LHsBind GhcTc -> Bool
allMatchesChecked dflags bind = not (hasExplicitPatError bind) && go bind
  where
    go :: Data a => a -> Bool
    go node
      | Just mg <- cast node :: Maybe (MatchGroup GhcTc (LHsExpr GhcTc)) =
          groupChecked mg && and (gmapQ go node)
      | Just mg <- cast node :: Maybe (MatchGroup GhcTc (LHsCmd GhcTc)) =
          groupChecked mg && and (gmapQ go node)
      | Just (BindStmt _ pat _) <- cast node :: Maybe (StmtLR GhcTc GhcTc (LHsExpr GhcTc)) =
          isSimpleIrrefutablePat (unLoc pat) && and (gmapQ go node)
      | Just (BindStmt _ pat _) <- cast node :: Maybe (StmtLR GhcTc GhcTc (LHsCmd GhcTc)) =
          isSimpleIrrefutablePat (unLoc pat) && and (gmapQ go node)
      | Just (ApplicativeArgOne _ pat _ _) <- cast node :: Maybe (ApplicativeArg GhcTc) =
          isSimpleIrrefutablePat (unLoc pat) && and (gmapQ go node)
      | hasNoExpr node = True
      | otherwise = and (gmapQ go node)

    groupChecked :: MatchGroup GhcTc body -> Bool
    groupChecked (MG { mg_ext = MatchGroupTc { mg_origin = origin }, mg_alts = L _ alts }) =
      requiresPMC origin && all (exhaustive dflags . m_ctxt . unLoc) alts

    -- Reject refutable patterns in do/ApplicativeDo bind statements so that
    -- monadic pattern failure (patError) is never suppressed by we_checked.
    isSimpleIrrefutablePat :: Pat GhcTc -> Bool
    isSimpleIrrefutablePat pat = case pat of
      WildPat {}                       -> True
      VarPat {}                        -> True
      LazyPat {}                       -> True
      ParPat _ p                       -> isSimpleIrrefutablePat (unLoc p)
      BangPat _ p                      -> isSimpleIrrefutablePat (unLoc p)
      AsPat _ _ p                      -> isSimpleIrrefutablePat (unLoc p)
      SigPat _ p _                     -> isSimpleIrrefutablePat (unLoc p)
      XPat (CoPat _ p _)               -> isSimpleIrrefutablePat p
      XPat (ExpansionPat _ p)          -> isSimpleIrrefutablePat p
      XPat (NativeExistsPat _ _ _ _ p) -> isSimpleIrrefutablePat p
      _                                -> False

-- | Parts of a typechecked binding that contain no source expression. The
-- generic walks stop there, because types and evidence are large.
hasNoExpr :: Data a => a -> Bool
hasNoExpr node =
  isJust (cast node :: Maybe Type) || isJust (cast node :: Maybe Coercion)
    || isJust (cast node :: Maybe HsWrapper) || isJust (cast node :: Maybe TcEvBinds)
    || isJust (cast node :: Maybe Var) || isJust (cast node :: Maybe SrcSpan)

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
  , cc_fam_envs :: !FamInstEnvs
  , cc_non_pos  :: !(TyCon -> Bool)
  , cc_rule_heads :: !NameSet
    -- ^ The heads of the rewrite rules of the module that GHC does not trust
  , cc_asserted :: !NameSet
    -- ^ The functions of the module with a TERMINATING pragma
  , cc_certified :: Name -> Bool
    -- ^ Does the function have a certified source table?
  , cc_source_import :: Name -> Bool
    -- ^ Does the name come from a {-# SOURCE #-} import?
  , cc_rewritten :: Id -> Bool
    -- ^ Can a visible rewrite rule that GHC does not trust replace a call
    -- of this imported function?
  , cc_ev_env :: !(VarEnv CoreExpr)
    -- ^ Acyclic top-level dictionary evidence bindings.
  , cc_local_dfuns :: !(NameEnv LocalDFun)
    -- ^ Local dictionary functions of this module.
  }

-- | Does a name come from a module that this module imports through a
-- {-# SOURCE #-} import? See Note [Totality of imported functions].
sourceImported :: TcGblEnv -> Name -> Bool
sourceImported tcg_env n = case nameModule_maybe n of
  Just m | Just (_, gwib) <- lookupInstalledModuleEnv (imp_direct_dep_mods (tcg_imports tcg_env))
                                                      (mkModule (moduleUnitId m) (moduleName m))
         -> gwib_isBoot gwib == IsBoot
  _ -> False

-- | The functions of the module that a rewrite rule can replace, unless GHC
-- trusts the rules of this unit. See Note [Totality and rewrite rules].
untrustedRuleHeads :: HscEnv -> TcGblEnv -> NameSet
untrustedRuleHeads hsc_env tcg_env
  | bootRuleUnit (hsc_units hsc_env) (moduleUnitId (tcg_mod tcg_env)) = emptyNameSet
  | otherwise = sourceRuleOwners (tcg_rules tcg_env)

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
    verdicts or from a {-# SOURCE #-} import, makes the caller unknown. A
    boot interface has no bodies, so it has no verdicts. In a cycle of
    modules through an hs-boot file, each module sees the other's functions
    without verdicts, so nothing on the cycle is total.
  * A rewrite rule that GHC does not trust can replace a call of an
    imported function (Note [Totality and rewrite rules]).
-}

-- | Classify one SCC of top-level bindings (a unit), after the units it
-- depends on. See Note [Totality of desugared Core].
classifyUnit :: ClassifyCtx -> NameEnv TotalityStatus -> SCC (TopBinding, BindingCore)
             -> NameEnv TotalityStatus
classifyUnit ctx status_env scc =
  extendNameEnvList status_env (analyseUnit ctx status_env members)
  where
    members = sortBy (\(a, _) (b, _) -> compareTopBinding a b) (flattenSCC scc)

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
  , nd_extra       :: ![TotalityReason]
    -- ^ Reasons that do not come from the walk, such as missing cases
  , nd_asserted_by :: !(Maybe Name)
    -- ^ The enclosing top-level TERMINATING binding, if any
  }

-- | The walk environment of one node.
data WalkEnv = WalkEnv
  { we_self       :: !Id
  , we_pats       :: ![SizePat]
  , we_aliases    :: !(VarEnv Id)
  , we_dict_exprs :: !(VarEnv CoreExpr)
    -- ^ Local non-recursive dictionary bindings deferred until use so direct
    -- method selection on an imported 'TotalityDFun' checks only the selected
    -- field. See Note [Totality of class instances and methods].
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
  , we_nodes      :: !(VarEnv NodeShape)
  , we_checked    :: Bool
  , we_bound      :: !VarSet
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

-- | What the walk of a node finds.
data WalkOut = WalkOut
  { wo_bad     :: [TotalityReason]
  , wo_assumed :: [Name]
  , wo_calls   :: [CallSite]
  , wo_refs    :: [Id]
  , wo_vals    :: [Id]
  , wo_defs    :: [NodeDef]
  }

instance Semi.Semigroup WalkOut where
  (<>) = andOut

-- | Combine the findings of two walks.
andOut :: WalkOut -> WalkOut -> WalkOut
andOut (WalkOut a1 m1 b1 c1 d1 e1) (WalkOut a2 m2 b2 c2 d2 e2) =
  WalkOut (a1 ++ a2) (m1 ++ m2) (b1 ++ b2) (c1 ++ c2) (d1 ++ d2) (e1 ++ e2)

instance Monoid WalkOut where
  mempty = WalkOut [] [] [] [] [] []

bad :: TotalityReason -> WalkOut
bad r = mempty { wo_bad = [r] }

assumed :: [Name] -> WalkOut
assumed ns = mempty { wo_assumed = ns }

-- | Sort and deduplicate names deterministically by 'stableNameCmp'.
nubSortNames :: [Name] -> [Name]
nubSortNames = dedup . sortBy stableNameCmp
  where
    dedup []       = []
    dedup [x]      = [x]
    dedup (x:y:xs)
      | x == y     = dedup (y:xs)
      | otherwise  = x : dedup (y:xs)

-- | Classify the members of one unit. See Note [Totality of desugared Core].
analyseUnit :: ClassifyCtx -> NameEnv TotalityStatus -> [(TopBinding, BindingCore)]
            -> [(Name, TotalityStatus)]
analyseUnit ctx status_env members =
  [ (tbName tb, status)
  | (tb, bc) <- members
  , let status = case bc_coverage bc of
          Just r | null (bc_pairs bc) -> NotTotal r
          _ -> case [ b | (b, _) <- bc_pairs bc, idName b == tbName tb ] of
                 b : _ -> fromMaybe (NotTotal UnsupportedBinding) (lookupVarEnv node_status b)
                 []    -> NotTotal UnsupportedBinding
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
    -- some signatures, stands for that one.
    top_shapes :: NameEnv (Id, NodeShape)
    top_shapes = mkNameEnv [ (idName b, target emptyVarSet b rhs) | (b, rhs, _) <- top_pairs ]
      where
        rhss = mkVarEnv [ (b, rhs) | (b, rhs, _) <- top_pairs ]
        -- The set stops a cycle of aliases such as @x = y; y = x@.
        target seen b rhs = case splitNodeRhs rhs of
          (_, [], Var y)
            | not (y `elemVarSet` seen'), Just rhs' <- lookupVarEnv rhss y -> target seen' y rhs'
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
              , we_nodes      = emptyVarEnv
              , we_checked    = bc_checked bc
              , we_bound      = mkVarSet own
              }
          , nd_extra = [ r | (tb, bc') <- members, tbName tb == idName b, Just r <- [bc_coverage bc'] ]
                       ++ [ UncheckedLargeElim | isLargeElim (idType b), not (cc_certified ctx (idName b)) ]
                       ++ [ RuleHead | idName b `elemNameSet` cc_rule_heads ctx ]
                       ++ mapMaybe (castReason ctx) rhs_cos
          , nd_asserted_by = if idName b `elemNameSet` cc_asserted ctx
                             then Just (idName b)
                             else Nothing
          }
      | (b, rhs, bc) <- top_pairs
      , let (rhs_cos, bndrs, inner) = splitNodeRhs rhs
            own = filter isId bndrs
      ]

    walked :: [(NodeDef, WalkOut)]
    walked = go top_defs
      where
        go [] = []
        go (d : ds) = let out = walkNode ctx status_env top_shapes d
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
            , Just (NotTotal r) <- [lookupVarEnv acc v] ]
          own (d, out)
            | any isLargeElimReason (nd_extra d) = Just UncheckedLargeElim
            -- Only the coverage of a certified type-valued function counts.
            -- See Note [Totality of desugared Core].
            | isLargeElim (idType (nd_var d)) = firstReason (nd_extra d)
            | otherwise = firstReason (nd_extra d ++ wo_bad out ++ callee_bad out)
          firstReason [] = Nothing
          firstReason rs = Just (List.minimumBy (comparing reasonRank) rs)
          isLargeElimReason UncheckedLargeElim = True
          isLargeElimReason _                  = False
          owns = [ (d, r) | m@(d, _) <- ms, Just r <- [own m] ]
          all_asserted = all (isJust . nd_asserted_by . fst) ms
          scc_assumed = nubSortNames $
            [ nm | (d, _) <- ms, Just nm <- [nd_asserted_by d] ]
            ++ concat [ wo_assumed out
                      | (d, out) <- ms
                      , not (isLargeElim (idType (nd_var d))) ]
            ++ concat [ ns
                      | (d, out) <- ms
                      , not (isLargeElim (idType (nd_var d)))
                      , v <- wo_refs out
                      , not (v `elemVarSet` in_scc)
                      , Just (TotalAssuming ns) <- [lookupVarEnv acc v] ]
          withAssumed Total | not (null scc_assumed) = TotalAssuming scc_assumed
          withAssumed s                              = s
          escapes = [ v | (_, out) <- ms, v <- wo_vals out, v `elemVarSet` in_scc ]
          cyclic = case scc of
            CyclicSCC {} -> True
            AcyclicSCC _ -> False
          calls = [ c | (_, out) <- ms, c <- wo_calls out, cs_callee c `elemVarSet` in_scc ]
          verdict
            | (d0, r0) : _ <- owns =
                \d -> case lookup (nd_var d) [ (nd_var d', r) | (d', r) <- owns ] of
                        Just r  -> NotTotal r
                        Nothing -> NotTotal (CallsNotTotal (idName (nd_var d0)) r0)
            | not all_asserted, v : _ <- escapes =
                const (NotTotal (EscapingRecursion (idName v)))
            | cyclic, not all_asserted =
                let status = sizeChangeStatus ms calls
                in \d -> withAssumed (startCycleAt (idName (nd_var d)) status)
            | otherwise = const (withAssumed Total)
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
           SctTerminates -> Total
           SctTooLarge   -> NotTotal TooManyGraphs
           SctNoDecrease _ path ->
             let path_calls = [ c | i <- path, Just c <- [listToMaybe (drop i calls)] ]
                 names = case path_calls of
                   c : _ -> idName (cs_caller c) : map (idName . cs_callee) path_calls
                   []    -> []
             in NotTotal (NoDecrease names)

    -- Report the cycle of a 'NoDecrease' reason from the node itself.
    startCycleAt n (NotTotal (NoDecrease ns@(_ : _)))
      | (pre, post@(_ : _)) <- break (== n) (init ns) = NotTotal (NoDecrease (post ++ pre ++ [n]))
    startCycleAt _ status = status

    isLargeElim ty = tcIsLiftedTypeKind (resultType ty)
    resultType ty = case coreFullView ty of
      ForAllTy _ _ body   -> resultType body
      FunTy _ _ _ _ body  -> resultType body
      DepFunTy _ _ body   -> resultType body
      DepDictTy _ body    -> resultType body
      other               -> other

-- | Walk the body of one node. See Note [Totality of desugared Core].
walkNode :: ClassifyCtx -> NameEnv TotalityStatus -> NameEnv (Id, NodeShape) -> NodeDef
         -> WalkOut
walkNode ctx status_env top_shapes def = walkExpr (nd_env def) (nd_body def)
  where
    this_mod = cc_this_mod ctx
    non_pos  = cc_non_pos ctx

    walkExpr :: WalkEnv -> CoreExpr -> WalkOut
    walkExpr env expr = case expr of
      Var v -> walkHead env v []
      Lit _ -> mempty
      App {} -> case collectArgs expr of
        (f, args)
          | (head_cos, Var v) <- peelHead f -> foldMap castOut head_cos `andOut` walkHead env v args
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
      Coercion _ -> mempty
      Pack _ _ inner -> walkExpr env inner
      Unpack _ x pkg body ->
        walkExpr env pkg `andOut` walkExpr (aliasTo env x pkg (forget [x] env)) body

    castOut co = maybe mempty bad (castReason ctx co)

    walkHead :: WalkEnv -> Id -> [CoreExpr] -> WalkOut
    walkHead env v args
      -- Class selector applied to an imported dictionary function with
      -- per-field verdicts: check only the selected field plus arguments.
      -- See Note [Totality of class instances and methods].
      | Just cls <- isClassOpId_maybe v
      , classKey cls /= withDictClassKey
      , Just sel_idx <- List.elemIndex v (classAllSelIds cls)
      , d : rest <- val_args
      , Just (dfun, dfun_args) <- resolveImportedDFun 16 env d
      , TotalityDFun vs <- totalityInfo (idInfo dfun)
      , Just verdict <- listToMaybe (drop sel_idx vs)
      = importedVerdictOut dfun verdict
          `andOut` foldMap (walkExpr env) dfun_args
          `andOut` foldMap (walkExpr env) rest

      -- Imported default method with known dictionary selections applied to a
      -- local dictionary function: check the default method verdict and walk
      -- only the selected fields of the local dictionary function.
      -- See Note [Totality of class instances and methods].
      | isDefaultMethodOcc (getOccName (idName v))
      , isExternalName (idName v)
      , nameModule_maybe (idName v) /= Just this_mod
      , TotalityDefault verdict (Just sel_idxs) <- totalityInfo (idInfo v)
      , d : rest <- val_args
      , Just (ldf, dfun_args) <- resolveLocalDFunInWalk 16 env d
      , equalLength (ldf_bndrs ldf) dfun_args
      , Just fields <- traverse (\i -> listToMaybe (drop i (ldf_fields ldf))
                                       >>= substCoreArgsMaybe (zip (ldf_bndrs ldf) dfun_args))
                                sel_idxs
      = importedVerdictOut v verdict
          `andOut` foldMap (walkExpr env) dfun_args
          `andOut` foldMap (walkExpr env) fields
          `andOut` foldMap (walkExpr env) rest

      | otherwise = headOut `andOut` foldMap (walkExpr env) args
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
      | isDeadEndId v && not (hasTotalVerdict v) = bad (CallsBottom name)
      | Just dc <- dataConOf v =
          if non_pos (dataConTyCon dc) then bad (NonPositiveType (tyConName (dataConTyCon dc))) else mempty
      | isFCallId v = bad (ForeignCall name)
      | Just op <- isPrimOpId_maybe v =
          if primOpOkForSpeculation op then mempty else bad (UnsafePrimOp name)
      | any (v `hasKey`) literalKeys = mempty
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
      Total            -> mempty
      TotalAssuming ns -> assumed ns
      NotTotal r
        | not (isExternalName (idName v)) && isDictTy (idType v) ->
            case r of
              UsesInstance {}   -> bad r
              CallsNotTotal {}  -> bad r
              CallsImported {}  -> bad r
              CallsUnchecked {} -> bad r
              _                 -> bad (UsesInstance (dfunHead (idType v)))
        | otherwise -> bad (CallsNotTotal (idName v) r)

    -- An empty-case eliminator such as @absurd :: Void -> a@ receives a
    -- bottoming demand signature at @-O1@, so 'isDeadEndId' is True even
    -- though its defining module verified it as total. Trust a recorded total
    -- verdict before treating the identifier as bottoming.
    hasTotalVerdict v = case totalityInfo (idInfo v) of
      TotalityFun verdict       -> isTotalVerdict verdict
      TotalityDFun vs           -> all isTotalVerdict vs
      TotalityDefault verdict _ -> isTotalVerdict verdict
      TotalityUnchecked         -> False
      where
        isTotalVerdict VerdictTotal             = True
        isTotalVerdict (VerdictTotalAssuming _) = True
        isTotalVerdict (VerdictNotTotal _ _)    = False

    verdictOut name verdict = case verdict of
      VerdictTotal              -> mempty
      VerdictTotalAssuming []   -> assumed [name]
      VerdictTotalAssuming ns   -> assumed ns
      VerdictNotTotal k c       -> bad (CallsImported name k c)

    importedVerdictOut v verdict
      | idName v `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v =
          bad (CallsImported (idName v) ReasonRuleHead Nothing)
      | otherwise = verdictOut (idName v) verdict

    -- See Note [Totality of imported functions].
    importedOut v
      | name `elemNameSet` cc_rule_heads ctx || cc_rewritten ctx v =
          bad (CallsImported name ReasonRuleHead Nothing)
      | otherwise = case totalityInfo (idInfo v) of
          TotalityFun verdict       -> verdictOut name verdict
          TotalityDFun vs           -> foldMap (verdictOut name) vs
          TotalityDefault verdict _ -> verdictOut name verdict
          TotalityUnchecked
            | cc_source_import ctx name -> bad (CallsSourceImport name)
            | isDFunId v                -> bad (UsesInstance (dfunHead (idType v)))
            | otherwise                 -> bad (CallsUnchecked name)
      where
        name = idName v

    lookupDictExpr env x = case lookupVarEnv (we_dict_exprs env) x of
      Just e  -> Just e
      Nothing -> lookupVarEnv (cc_ev_env ctx) x

    -- Resolve a dictionary expression (without stripping casts) to an imported
    -- dictionary function application.
    resolveImportedDFun :: Int -> WalkEnv -> CoreExpr -> Maybe (Id, [CoreArg])
    resolveImportedDFun 0 _ _ = Nothing
    resolveImportedDFun fuel env expr = case expr of
      Tick _ inner -> resolveImportedDFun fuel env inner
      _ -> case collectArgs expr of
        (Var df, args)
          | isDFunId df
          , isExternalName (idName df)
          , nameModule_maybe (idName df) /= Just this_mod
          -> Just (df, args)
        (Var x, args)
          | Just rhs <- lookupDictExpr env x
          -> resolveImportedDFun (fuel - 1) env (mkApps rhs args)
        _ -> Nothing

    -- Resolve a dictionary expression to a local dictionary function
    -- application during the walk.
    resolveLocalDFunInWalk :: Int -> WalkEnv -> CoreExpr -> Maybe (LocalDFun, [CoreArg])
    resolveLocalDFunInWalk 0 _ _ = Nothing
    resolveLocalDFunInWalk fuel env expr = case collectArgs (stripCasts expr) of
      (Var df, args)
        | Just ldf <- lookupNameEnv (cc_local_dfuns ctx) (idName df)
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
      | isNodeRhs b rhs =
          let (shape, d) = localNode env env b rhs
              env' = env { we_nodes = extendVarEnv (we_nodes env) b shape }
          in mempty { wo_defs = [d] } `andOut` walkExpr (withNode (forget [b] env') (b, shape)) body
      | isDictTy (idType b)
      , isJust (resolveImportedDFun 16 env rhs) =
          let env' = (aliasTo env b rhs (forget [b] env))
                       { we_dict_exprs = extendVarEnv (we_dict_exprs env) b rhs }
          in walkExpr env' body
      | otherwise = walkExpr env rhs `andOut` walkExpr (aliasTo env b rhs (forget [b] env)) body
    walkLet env (Rec pairs) body =
      let shapes = [ (b, NodeShape (length (we_pats env)) (ownArity b rhs)) | (b, rhs) <- pairs ]
          env'   = env { we_nodes = foldl' (\m (b, s) -> extendVarEnv m b s) (we_nodes env) shapes }
          defs   = [ snd (localNode env env' b rhs) | (b, rhs) <- pairs ]
      in mempty { wo_defs = defs } `andOut` walkExpr env' body

    withNode env (b, shape) = env { we_nodes = extendVarEnv (we_nodes env) b shape }

    isNodeRhs b rhs = isJoinId b || ownArity b rhs > 0
    ownArity _ rhs = let (_, bndrs, _) = splitNodeRhs rhs in length (filter isId bndrs)

    -- A local node: its lifted parameters are the current parameters of the
    -- enclosing node, then its own. See Note [Totality of desugared Core].
    localNode :: WalkEnv -> WalkEnv -> Id -> CoreExpr -> (NodeShape, NodeDef)
    localNode outer scope b rhs =
      let (rhs_cos, bndrs, inner) = splitNodeRhs rhs
          own   = filter isId bndrs
          shape = NodeShape (length (we_pats outer)) (length own)
          env   = (forget own scope)
                    { we_self = b
                    , we_pats = we_pats outer ++ map SizeVar own }
      in (shape, NodeDef { nd_var = b, nd_body = inner, nd_env = env
                         , nd_extra = mapMaybe (castReason ctx) rhs_cos
                         , nd_asserted_by = nd_asserted_by def })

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
        posOut = case con of
          DataAlt dc | non_pos (dataConTyCon dc) -> bad (NonPositiveType (tyConName (dataConTyCon dc)))
          _ -> mempty
        env1 = aliasTo env b scrut (forget (b : fields) env)
        -- See Note [Higher-order structural subterms and Acc].
        env2 = case con of
          DataAlt dc ->
            let mb_root  = hoValRoot env scrut
                ho_fs    = hoRecFields (cc_fam_envs ctx) non_pos dc ordinary_fields
                ho_pairs = [ (f, fromMaybe f mb_root) | f <- ho_fs ]
                fo_pairs = case mb_root of
                  Just root ->
                    [ (x, root)
                    | x <- firstOrderRecFields (cc_fam_envs ctx) non_pos dc ordinary_fields
                    ]
                  Nothing -> []
                env_ho = env1
                  { we_ho_funs = extendVarEnvList (we_ho_funs env1) ho_pairs
                  , we_ho_vals = extendVarEnvList (we_ho_vals env1) fo_pairs
                  }
            in case scrutVar env scrut of
                 Just v  -> refine dc val_fields v env_ho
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
    sizeArgOf :: WalkEnv -> CoreExpr -> SizeArg
    sizeArgOf env e = case collectArgs (stripCasts e) of
      (Var f, args)
        | Just dc <- dataConOf f
        -> ArgCon dc [] (map (sizeArgOf env) (filter isValArg args))
      (Var x, []) ->
        let x' = resolve env x
        in case lookupVarEnv (we_ho_vals env) x' of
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
hoRecFields :: FamInstEnvs -> (TyCon -> Bool) -> DataCon -> [Var] -> [Id]
hoRecFields fam_envs non_pos dc ordinary_fields
  | non_pos tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isHoRecField fam_envs non_pos tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Pattern-bound fields of @dc@ whose declared type is a direct first-order
-- occurrence of a datatype in the same strictly positive inductive SCC as
-- @dc@ (with no function arrows).
-- See Note [Higher-order structural subterms and Acc].
firstOrderRecFields :: FamInstEnvs -> (TyCon -> Bool) -> DataCon -> [Var] -> [Id]
firstOrderRecFields fam_envs non_pos dc ordinary_fields
  | non_pos tc = []
  | otherwise  =
      [ f
      | (f, arg_ty) <- repAltFields dc ordinary_fields
      , isFirstOrderRecField fam_envs non_pos tc arg_ty
      ]
  where
    tc = dataConTyCon dc

-- | Does @ty@ take at least one value argument and return a datatype in the
-- same strictly positive inductive SCC as @tc@?
isHoRecField :: FamInstEnvs -> (TyCon -> Bool) -> TyCon -> Type -> Bool
isHoRecField fam_envs non_pos tc ty0 = go False (normaliseField fam_envs ty0)
  where
    go seen_arrow ty = case coreFullView ty of
      FunTy _ _ _ _ res  -> go True res
      DepFunTy _ _ res   -> go True res
      ForAllTy _ _ res   -> go seen_arrow res
      DepDictTy _ res    -> go seen_arrow res
      CastTy inner _     -> go seen_arrow inner
      TyConApp res_tc _  -> seen_arrow && sameInductiveScc fam_envs non_pos tc res_tc
      _                  -> False

-- | Does @ty@ directly name a datatype in the same strictly positive inductive
-- SCC as @tc@ with no function arrows?
isFirstOrderRecField :: FamInstEnvs -> (TyCon -> Bool) -> TyCon -> Type -> Bool
isFirstOrderRecField fam_envs non_pos tc ty0 = go (normaliseField fam_envs ty0)
  where
    go ty = case coreFullView ty of
      CastTy inner _    -> go inner
      TyConApp res_tc _ -> sameInductiveScc fam_envs non_pos tc res_tc
      _                 -> False

-- | Does @ty@ still expect at least one value argument (after stripping
-- outer erased quantifiers, dictionary binders, and casts)?
isFunLikeType :: FamInstEnvs -> Type -> Bool
isFunLikeType fam_envs ty0 = go (normaliseField fam_envs ty0)
  where
    go ty = case coreFullView ty of
      FunTy {}         -> True
      DepFunTy {}      -> True
      ForAllTy _ _ res -> go res
      DepDictTy _ res  -> go res
      CastTy inner _   -> go inner
      _                -> False

-- | Is @res_tc@ in the same strictly positive inductive SCC as @tc@?
sameInductiveScc :: FamInstEnvs -> (TyCon -> Bool) -> TyCon -> TyCon -> Bool
sameInductiveScc fam_envs non_pos tc res_tc
  | res_tc == tc = True
  | isAlgTyCon res_tc
  , not (isClassTyCon res_tc)
  , not (isFamilyTyCon res_tc)
  , not (isAbstractTyCon res_tc)
  , not (non_pos res_tc)
  , sameUnit tc res_tc
  = tyConReaches fam_envs res_tc tc
  | otherwise = False
  where
    sameUnit t t' =
      fmap moduleUnit (nameModule_maybe (tyConName t))
        == fmap moduleUnit (nameModule_maybe (tyConName t'))

-- | Is @target@ reachable from @start@ through constructor fields of algebraic
-- datatypes in the same unit?
tyConReaches :: FamInstEnvs -> TyCon -> TyCon -> Bool
tyConReaches fam_envs start target = search emptyNameSet [start]
  where
    target_nm = tyConName target
    start_unit = fmap moduleUnit (nameModule_maybe (tyConName start))

    search _ [] = False
    search seen (t : ts)
      | tyConName t == target_nm = True
      | tyConName t `elemNameSet` seen = search seen ts
      | otherwise =
          let next =
                [ t'
                | dc <- tyConDataCons t
                , let (_, _, eq_spec, theta, orig_args, _) = dataConFullSig dc
                , ty <- eqSpecPreds eq_spec ++ theta ++ map scaledThing orig_args
                , t' <- reachableTyCons fam_envs ty
                , isAlgTyCon t'
                , not (isClassTyCon t')
                , not (isFamilyTyCon t')
                , not (isAbstractTyCon t')
                , fmap moduleUnit (nameModule_maybe (tyConName t')) == start_unit
                ]
          in search (extendNameSet seen (tyConName t)) (next ++ ts)

-- | The lambdas of a node, also under casts and ticks: the casts, the
-- binders and the body. A call of the node passes its arguments to the
-- lambdas.
splitNodeRhs :: CoreExpr -> ([Coercion], [Var], CoreExpr)
splitNodeRhs e = case e of
  Cast inner co -> let (cs, bs, body) = splitNodeRhs inner in (co : cs, bs, body)
  Tick _ inner  -> splitNodeRhs inner
  Lam b inner   -> let (cs, bs, body) = splitNodeRhs inner in (cs, b : bs, body)
  _             -> ([], [], e)

-- | A cast through a non-positive datatype is a positivity obligation.
-- See Note [Totality of desugared Core].
castReason :: ClassifyCtx -> Coercion -> Maybe TotalityReason
castReason ctx co =
  listToMaybe [ NonPositiveType (tyConName tc)
              | ty <- [coercionLKind co, coercionRKind co]
              , tc <- reachableTyCons (cc_fam_envs ctx) ty, cc_non_pos ctx tc ]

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

-- | The TyCons whose positivity a binding's Core can need.
coreTyCons :: CoreExpr -> [TyCon]
coreTyCons expr = case expr of
  Var v | Just dc <- isDataConWorkId_maybe v -> [dataConTyCon dc]
        | Just dc <- isDataConWrapId_maybe v -> [dataConTyCon dc]
        | otherwise -> []
  Lit _ -> []
  App f a -> coreTyCons f ++ coreTyCons a
  Lam _ b -> coreTyCons b
  Let (NonRec _ r) b -> coreTyCons r ++ coreTyCons b
  Let (Rec ps) b -> concatMap (coreTyCons . snd) ps ++ coreTyCons b
  Case s _ _ alts -> coreTyCons s ++ concat [ altTcs con ++ coreTyCons r | Alt con _ r <- alts ]
  Cast e co -> coreTyCons e ++ nonDetEltsUniqSet (tyConsOfType (coercionLKind co))
                            ++ nonDetEltsUniqSet (tyConsOfType (coercionRKind co))
  Tick _ e -> coreTyCons e
  Type _ -> []
  Coercion _ -> []
  Pack _ _ e -> coreTyCons e
  Unpack _ _ p b -> coreTyCons p ++ coreTyCons b
  where
    altTcs (DataAlt dc) = [dataConTyCon dc]
    altTcs _            = []

-- | Is a TyCon not strictly positive? A local TyCon uses the analysis of the
-- whole module. The imported TyCons that the module reaches get their SCCs
-- from one graph. The table is lazy, so each TyCon is analysed at most once.
-- See Note [Positivity through type families and indices].
nonPositiveTyCon :: FamInstEnvs -> Module -> NameSet -> [TyCon] -> TyCon -> Bool
nonPositiveTyCon fam_envs this_mod local_non_pos universe = \tc ->
  fromMaybe (compute tc) (lookupNameEnv memo (tyConName tc))
  where
    memo = mkNameEnv [ (tyConName tc, compute tc) | tc <- universe ]
    compute tc
      | isLocal tc = tyConName tc `elemNameSet` local_non_pos
      | not (isImportedData tc) = False
      | otherwise = not (isStrictlyPositiveDatatype fam_envs (sccOf tc) tc)

    isLocal tc = nameModule_maybe (tyConName tc) == Just this_mod
    isImportedData tc =
      not (isLocal tc) && isAlgTyCon tc && not (isClassTyCon tc)
        && not (isAbstractTyCon tc) && not (isFamilyTyCon tc)

    -- Each imported TyCon that the universe reaches, once, with the TyCons
    -- that its constructors mention. A cycle of TyCons cannot leave a unit,
    -- because the units do not depend on each other in a cycle, so the
    -- search stays in the unit of each TyCon.
    reached = go emptyNameSet (filter isImportedData universe)
      where
        go _ [] = []
        go seen (t : ts)
          | tyConName t `elemNameSet` seen = go seen ts
          | otherwise =
              let next = [ t' | t' <- fieldTyCons t, isImportedData t', sameUnit t t' ]
              in (t, next) : go (extendNameSet seen (tyConName t)) (next ++ ts)

    sameUnit t t' = fmap moduleUnit (nameModule_maybe (tyConName t))
                      == fmap moduleUnit (nameModule_maybe (tyConName t'))

    fieldTyCons t =
      [ t'
      | dc <- tyConDataCons t
      , let (_, _, eq_spec, theta, orig_args, _) = dataConFullSig dc
      , ty <- eqSpecPreds eq_spec ++ theta ++ map scaledThing orig_args
      , t' <- reachableTyCons fam_envs ty ]

    scc_env = mkNameEnv
      [ (tyConName t, names)
      | scc <- stronglyConnCompFromEdgedVerticesUniq
                 [ DigraphNode t (tyConName t) (map tyConName next) | (t, next) <- reached ]
      , let ts = flattenSCC scc
            names = mkNameSet (map tyConName ts)
      , t <- ts ]
    sccOf tc = fromMaybe (unitNameSet (tyConName tc)) (lookupNameEnv scc_env (tyConName tc))

-- | Find the data and newtype declarations of the module that contain a
-- non-strictly-positive recursive occurrence.
-- See Note [Positivity through type families and indices].
findNonPositiveDatatypes :: FamInstEnvs -> Module -> [TyCon] -> [TyCon]
findNonPositiveDatatypes fam_envs this_mod tcs =
  [ tc
  | tc <- sortBy (\a b -> compareSpanAndName (nameSrcSpan (tyConName a)) (tyConName a)
                                             (nameSrcSpan (tyConName b)) (tyConName b)) local_tcs
  , let scc_names = fromMaybe (unitNameSet (tyConName tc))
                              (lookupNameEnv scc_env (tyConName tc))
  , not (isStrictlyPositiveDatatype fam_envs scc_names tc)
  ]
  where
    -- The analysis includes generated TyCons, such as the representation
    -- TyCons of data family instances; the report leaves them out.
    local_tcs =
      [ tc
      | tc <- tcs
      , isAlgTyCon tc
      , not (isClassTyCon tc)
      , not (isFamilyTyCon tc)
      , not (isAbstractTyCon tc)
      , nameModule_maybe (tyConName tc) == Just this_mod
      ]
    local_set = mkNameSet (map tyConName local_tcs)
    nodes =
      [ DigraphNode tc (tyConName tc) (datatypeDeps tc)
      | tc <- local_tcs
      ]
    sccs = stronglyConnCompFromEdgedVerticesUniq nodes
    scc_env = mkNameEnv
      [ (tyConName tc, scc_names)
      | scc <- sccs
      , let members   = case scc of
                          AcyclicSCC tc  -> [tc]
                          CyclicSCC  mts -> mts
            scc_names = mkNameSet (map tyConName members)
      , tc <- members
      ]

    datatypeDeps :: TyCon -> [Name]
    datatypeDeps tc =
      [ nm
      | dc <- tyConDataCons tc
      , let (_, _, eq_spec, theta, orig_args, _) = dataConFullSig dc
            tys = eqSpecPreds eq_spec ++ theta ++ map scaledThing orig_args
      , ty <- tys
      , dep_tc <- reachableTyCons fam_envs ty
      , let nm = tyConName dep_tc
      , nm `elemNameSet` local_set
      ]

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
    or of a closed type family without equations, stands for. Another module
    can add an instance that makes the application equal to the datatype.
    So such an application counts as an occurrence of every TyCon
    ('isOpaqueFamily'). An application whose kind cannot hold the type of a
    value, such as `n + 1 :: Natural`, does not count.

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

The normalisation uses a fuel bound, so that a looping family cannot make
the check loop.
-}

-- | Normalise the type families of a constructor field.
-- See Note [Positivity through type families and indices].
normaliseField :: FamInstEnvs -> Type -> Type
normaliseField fam_envs ty =
  reductionReducedType (normaliseTypeWithFuel 64 fam_envs Nominal (expandTypeSynonyms ty))

-- | The TyCons that a type mentions after normalisation, including the TyCons
-- on the right-hand sides of the closed family equations that it reaches.
-- See Note [Positivity through type families and indices].
reachableTyCons :: FamInstEnvs -> Type -> [TyCon]
reachableTyCons fam_envs ty0 = go emptyNameSet [normaliseField fam_envs ty0] []
  where
    go _ [] acc = acc
    go seen (ty : tys) acc =
      let tcs   = nonDetEltsUniqSet (tyConsOfType ty)
          fams  = [ tc | tc <- tcs, isFamilyTyCon tc, not (tyConName tc `elemNameSet` seen) ]
          seen' = extendNameSetList seen (map tyConName fams)
      in go seen' (concatMap familyRhss fams ++ tys) (tcs ++ acc)

    familyRhss fam = map (expandTypeSynonyms . coAxBranchRHS) (closedFamilyBranches fam)

-- | The equations of a closed type family.
closedFamilyBranches :: TyCon -> [CoAxBranch]
closedFamilyBranches fam =
  maybe [] (fromBranches . coAxiomBranches) (closedFamilyTyConCoAxiom_maybe fam)

-- | An open family, or a closed type family without equations, whose
-- applications can be types of values.
-- See Note [Positivity through type families and indices].
isOpaqueFamily :: TyCon -> Bool
isOpaqueFamily tc =
  isFamilyTyCon tc && null (closedFamilyBranches tc) && kindHoldsTypes (tyConResKind tc)

-- | Can a type of this kind be, or contain, the type of a value? A kind can
-- when it mentions @TYPE@, @CONSTRAINT@, a type family, a class, an abstract
-- datatype, a variable of such a kind, or a datatype whose instantiated
-- constructor fields or existential kinds hold types, as @data Box = B
-- (Type -> Type)@ or @[Type]@ has. So @Natural@, @[Natural]@, @Bool -> Bool@
-- and @UTerm n@ with @n :: Nat@ cannot.
-- See Note [Positivity through type families and indices].
kindHoldsTypes :: Kind -> Bool
kindHoldsTypes = go emptyNameSet
  where
    go :: NameSet -> Kind -> Bool
    go seen k = case coreFullView k of
      TyVarTy tv -> go seen (varType tv)

      TyConApp tc args
        | isTypeTc tc || isFamilyTyCon tc || isClassTyCon tc
          || isAbstractTyCon tc || isTypeSynonymTyCon tc
        -> True
        | isAlgTyCon tc
        -> if tyConName tc `elemNameSet` seen
           then any (go seen) args
           else let seen' = extendNameSet seen (tyConName tc)
                in any (conHoldsTypes seen' args) (tyConDataCons tc)
        | otherwise
        -> any (go seen) args

      AppTy f a -> go seen f || go seen a

      FunTy { ft_arg = arg, ft_res = res } -> go seen arg || go seen res

      ForAllTy _ bndr body -> go seen (binderType bndr) || go seen body

      DepFunTy _ b body -> go seen (varType b) || go seen body

      ExistsTy _ tv body -> go seen (varType tv) || go seen body

      DepDictTy b body -> go seen (varType b) || go seen body

      CastTy t _ -> go seen t

      LitTy _ -> False

      CoercionTy _ -> False

      TermVarTy v -> go seen (varType v)

      TermAppTy f arg -> go seen (varType f) || go seen arg

      ClassAppTy _ insts dict operand kind ->
        any (go seen) insts || go seen dict || go seen operand || go seen kind

    isTypeTc tc = tc `hasKey` tYPETyConKey || tc `hasKey` cONSTRAINTTyConKey

    conHoldsTypes :: NameSet -> [Type] -> DataCon -> Bool
    conHoldsTypes seen' args dc =
      let (univ_tvs, ex_tvs, _, _, orig_args, _) = dataConFullSig dc
          (univ_args, extra_args) = splitAt (length univ_tvs) args
          (bound_tvs, bound_args) = unzip
            [ (tv, arg) | (tv, arg) <- zip univ_tvs univ_args
                        , not (isCoercionTy arg) ]
          rem_univ_tvs = drop (length univ_args) univ_tvs
          src_fvs = tyCoVarsOfTypes (map varType rem_univ_tvs
                                     ++ map varType ex_tvs
                                     ++ map scaledThing orig_args)
          subst0 = extendSubstInScopeSetFromSource
                     (mkTvSubstPrs (zip bound_tvs bound_args)) src_fvs
          (subst1, rem_univ_tvs') = substVarBndrs subst0 rem_univ_tvs
          (subst2, ex_tvs') = substVarBndrs subst1 ex_tvs
      in any (go seen' . varType) rem_univ_tvs'
           || any (go seen' . varType) ex_tvs'
           || any (go seen' . substTy subst2 . scaledThing) orig_args
           || any (go seen') extra_args

-- | Does a type reach one of the given TyCons, or an opaque family?
mentionsTyCons :: FamInstEnvs -> NameSet -> Type -> Bool
mentionsTyCons fam_envs rec_tcs ty =
  any (\tc -> tyConName tc `elemNameSet` rec_tcs || isOpaqueFamily tc)
      (reachableTyCons fam_envs ty)

-- | Check that every constructor of a data or newtype declaration is strictly
-- positive with respect to its mutually recursive SCC.
isStrictlyPositiveDatatype :: FamInstEnvs -> NameSet -> TyCon -> Bool
isStrictlyPositiveDatatype fam_envs scc_names tc =
  all strictlyPositiveCon (tyConDataCons tc)
  where
    strictlyPositiveCon :: DataCon -> Bool
    strictlyPositiveCon dc =
      let (_, ex_tvs, eq_spec, theta, orig_args, _) = dataConFullSig dc
          constraints = eqSpecPreds eq_spec ++ theta
          risky = mkVarSet [ tv | tv <- ex_tvs, kindHoldsTypes (tyVarKind tv) ]
      in not (any (mentionsTyCons fam_envs scc_names) constraints)
           && all (strictlyPositiveInSet fam_envs scc_names risky . scaledThing) orig_args


-- | Check that no 'TyCon' in 'initial_rec_tcs' occurs to the left of an arrow,
-- inside a binder kind, under a type family, or in a non-strictly-positive
-- container argument; and that no variable in @risky_tvs@ occurs there
-- either. A risky variable in a strictly positive position is harmless.
-- See Note [Positivity through type families and indices].
strictlyPositiveInSet :: FamInstEnvs -> NameSet -> VarSet -> Type -> Bool
strictlyPositiveInSet fam_envs initial_rec_tcs risky_tvs ty_in =
  go initial_rec_tcs emptyVarSet (normaliseField fam_envs ty_in)
  where
    -- No occurrence: no variable that carries a recursive TyCon, and no
    -- recursive TyCon (also behind a family).
    no_occ rec_tcs pos_tvs ty =
      isEmptyVarSet (tyCoVarsOfType ty `intersectVarSet` pos_tvs)
        && not (mentionsTyCons fam_envs rec_tcs ty)

    -- Nothing that can become an occurrence: also no risky variable. A
    -- position that is not strictly positive needs this.
    no_risk rec_tcs pos_tvs ty =
      no_occ rec_tcs pos_tvs ty
        && isEmptyVarSet (tyCoVarsOfType ty `intersectVarSet` risky_tvs)

    go rec_tcs pos_tvs ty0
      | no_risk rec_tcs pos_tvs ty0 = True
      | otherwise = case coreFullView ty0 of
          TyVarTy _ -> True
          FunTy _ _ _ a b -> no_risk rec_tcs pos_tvs a && go rec_tcs pos_tvs b
          DepFunTy _ bndr b ->
            no_risk rec_tcs pos_tvs (varType bndr)
              && no_risk rec_tcs pos_tvs (idMult bndr)
              && go rec_tcs pos_tvs b
          ForAllTy _ bndr b ->
            no_risk rec_tcs pos_tvs (binderType bndr)
              && go rec_tcs (delVarSet pos_tvs (binderVar bndr)) b
          ExistsTy _ tv b ->
            no_risk rec_tcs pos_tvs (varType tv)
              && go rec_tcs (delVarSet pos_tvs tv) b
          DepDictTy d b ->
            no_risk rec_tcs pos_tvs (varType d) && go rec_tcs pos_tvs b
          CastTy t _ -> go rec_tcs pos_tvs t
          app@(AppTy {})
            -- An application of a variable in a strictly positive position
            -- is fine when its arguments have no occurrence.
            | (fun, args) <- splitAppTys app
            , Just _ <- getTyVar_maybe fun
            -> all (no_occ rec_tcs pos_tvs) args
          TyConApp tc args
            | isAlgTyCon tc
            , not (isClassTyCon tc)
            , not (isFamilyTyCon tc)
            , not (isAbstractTyCon tc)
            , let tc_tvs = tyConTyVars tc
            , equalLength args tc_tvs
            , all (\dc -> let (univ_tvs, _, eq_spec, _, _, _) = dataConFullSig dc
                              outer_pos = delVarSetList pos_tvs univ_tvs
                          in all (no_occ rec_tcs outer_pos . expandTypeSynonyms) (eqSpecPreds eq_spec))
                  (tyConDataCons tc)
            -> if tyConName tc `elemNameSet` rec_tcs
                 then all (\(tv, arg) -> no_occ rec_tcs pos_tvs arg || arg `eqType` mkTyVarTy tv)
                          (zip tc_tvs args)
                 else all (go rec_tcs pos_tvs) args &&
                      let active_tvs = mkVarSet [ tv | (tv, arg) <- zip tc_tvs args
                                                     , not (no_risk rec_tcs pos_tvs arg) ]
                          rec_tcs'   = extendNameSet rec_tcs (tyConName tc)
                          check_dc dc =
                            let (univ_tvs, _, eq_spec, _, orig_args, _) = dataConFullSig dc
                                inst = substTyWithUnchecked univ_tvs (mkTyVarTys tc_tvs)
                                eqs = [ (inst (mkTyVarTy lhs), inst rhs)
                                      | spec <- eq_spec, let (lhs, rhs) = eqSpecPair spec ]
                                dc_active = close_eq_active active_tvs eqs
                                fields = map (normaliseField fam_envs . inst . scaledThing) orig_args
                            in all (go rec_tcs' dc_active) fields
                          close_eq_active tvs eqs =
                            let step acc (l, r)
                                  | not (isEmptyVarSet (tyCoVarsOfType l `intersectVarSet` acc))
                                    || not (isEmptyVarSet (tyCoVarsOfType r `intersectVarSet` acc))
                                  = acc `unionVarSet` tyCoVarsOfType l `unionVarSet` tyCoVarsOfType r
                                  | otherwise = acc
                                tvs' = foldl' step tvs eqs
                            in if sizeVarSet tvs' == sizeVarSet tvs
                                 then tvs
                                 else close_eq_active tvs' eqs
                      in isEmptyVarSet active_tvs ||
                         all check_dc (tyConDataCons tc)
          _ -> False
