# Dependent Haskell roadmap status

This page gives the status of this GHC fork against the
[Dependent Haskell roadmap](https://ghc.serokell.io/dh) of Serokell. The
roadmap has 55 cards. The status is for 2026-12-02 on the branch
`dependent-haskell`.

The fork uses these design sources, in this order:

1. [GHC Proposal #378](https://github.com/ghc-proposals/ghc-proposals/blob/master/proposals/0378-dependent-type-design.rst)
   (*Design for Dependent Types*).
2. Other accepted GHC proposals.
3. Eisenberg's PhD thesis (2016) and the ICFP 2017 specification paper.
4. Agda.

[PROPOSAL-378.md](PROPOSAL-378.md) compares the fork with Proposal #378 and
its companion proposals.
[IMPLEMENTATION-NOTES.md](IMPLEMENTATION-NOTES.md) records the deviations and
the known limitations.

## Legend

- **Upstream status** is the status on the roadmap page: Completed,
  Accepted (a proposal waits for implementation) or Pending.
- **Fork status**:
  - **Implemented**: the example of the card, or the nearest form, works.
    When the card computes in types, GHC also rejects a wrong result.
  - **Partial**: some forms work and some do not. The note gives the main
    gap.
  - **Not implemented**: GHC rejects the example of the card.
  - **Upstream completed**: upstream GHC completed the card. The fork keeps
    it. A check of the example found no regression.
- An aggregate card has subtasks. It is Implemented only when all its
  subtasks are Implemented.
- **Evidence**: a name in backquotes is a test in `testsuite/tests`. The
  dependent tests are in `testsuite/tests/dependent`, including a card-by-card
  regression suite in `testsuite/tests/dependent/roadmap`. An entry such as
  L3 is in [IMPLEMENTATION-NOTES.md](IMPLEMENTATION-NOTES.md).

Summary: of the 30 cards that upstream does not mark completed, 16 are
Implemented, 11 are Partial and 3 are Not implemented. The other 25 cards are
Upstream completed.

## Status

| Card | Upstream status | Fork status | Note | Evidence |
| --- | --- | --- | --- | --- |
| [Dependent Haskell](https://ghc.serokell.io/dh#dependent-haskell) | Pending | Partial | Aggregate. The card example `index :: foreach (xs :: List a) -> Fin (length xs) -> a` works with a static list and a run-time list. | `NativeUserGuideSnippets`, `NativeProposal378Quantifiers`, `RoadmapDependentHaskell` |
| [Dependent retained quantifiers](https://ghc.serokell.io/dh#dependent-retained-quantifiers) | Pending | Partial | Aggregate of dependent products (partial) and dependent sums (implemented). | See the subtasks |
| [Dependent products](https://ghc.serokell.io/dh#dependent-products) | Pending | Partial | `foreach` arguments, dependent matches (including multi-index GADT branches, `!`/`StrictData` retained constructors, and `UNPACK` on non-coercion ordinary fields of positional retained constructors and dependent records), `foreach` callbacks, and calls of functions without checked equations as retained arguments (`U:f`) work. Retained `foreach` fields, dependent payload fields, and equality-bearing fields stay boxed. | `NativeAbsurdForEachCoverage`, `NativeLinearForEachAndExtendedLet`, `NativeIndexedFin`, `UnpackRetainedCon`, `UnpackRetainedRecord`, `UnpackEqRetained`, `RoadmapDependentProductsBroken`; L3, C1 |
| [Dependent sums](https://ghc.serokell.io/dh#dependent-sums) | Pending | Implemented | `some` types, `Pair`, refinement on a match, dependent records, `let`-bound dot receivers, nested dot projections (`b.inner.letters`), multi-constructor dependent records, and `UNPACK` on non-coercion ordinary fields of positional retained constructors and dependent records work. Boundary: `let` receivers must be non-cyclic, custom `HasField` instances take precedence, and retained `foreach` fields, dependent payload fields, and equality-bearing fields such as `!(a :~: b)` stay boxed (C4). | `NativeScopedSumMatch`, `NativeGadtRetainedSum`, `NativeParamDependentRecordUpdate`, `UnpackRetainedCon`, `UnpackRetainedRecord`, `UnpackEqRetained`, `RoadmapDependentSums`, `RoadmapDependentSumsBrokenLetDot`, `RoadmapDependentSumsBrokenNestedDot`, `RoadmapDependentSumsBrokenMultiCon`; C4 |
| [Dependent Core language](https://ghc.serokell.io/dh#dependent-core-language) | Pending | Partial | Native dependent Core passes Core Lint, STG Lint and Cmm Lint at `-O2`. No typing rules are written down. The Core equality is heterogeneous. | `NativeDepFunUnfolding`, `NativeSimplifier`, `NativeHomogeneousGadtBinders`; L7 |
| [Universal promotion](https://ghc.serokell.io/dh#universal-promotion) | Pending | Partial | Aggregate of the five promotion cards (function promotion, promote literals, and promote unboxed types are implemented; the other two are partial). | See the subtasks |
| [Promote literals](https://ghc.serokell.io/dh#promote-literals) | Pending | Implemented | `Natural`, `Char`, `Symbol`, `Int`, `Word`, `Integer` (small `'IS` and large `'IP`/`'IN`), `Double`, and `Float` literals promote in types and retained arguments, as do string literals at kind `String`, polymorphic numerals under `Num a`, and numerals at a user type through certified guard or `if` `Num` instances. Boundary: arbitrary uncertified `Num` instances and negative polymorphic numerals stay open. | `NativeIntLiterals`, `NativeAutoNumLiterals`, `NativeNumeralGhci`, `NativeStringLiteralKind`, `RoadmapPromoteLiteralsBrokenInteger`, `RoadmapPromoteLiteralsBrokenFractional`, `RoadmapPromoteLiteralsBrokenPoly`, `RoadmapPromoteLiteralsBrokenUserNumIf`, `DependentPromotedLiterals`, `DependentPromotedLiteralsRun` |
| [Promote Char](https://ghc.serokell.io/dh#promote-char) | Completed | Upstream completed |  | `T11342a` |
| [Promote Natural](https://ghc.serokell.io/dh#promote-natural) | Completed | Upstream completed |  | `T10776` |
| [Promote unboxed types](https://ghc.serokell.io/dh#promote-unboxed-types) | Pending | Implemented | Constructors with `Int` or `Integer` (including large `'IP`/`'IN`) fields promote, primitive literals (`Int#`, `Word#`, `Char#`, `Double#`, `Float#`) and unlifted kinds such as `(x :: Int#)`, `Word#`, `Char#`, `Double#`, `Float#`, `ByteArray#`, `Addr#`, and unboxed tuples work under `DependentTypes`. Boundary: `Text` literals stay open. | `NativeUnboxedTupleAndCharPrim`, `RoadmapPromoteUnboxedTypesBrokenIntegerField`, `RoadmapPromoteUnboxedTypesBrokenUnliftedKind`, `DependentUnliftedKinds` |
| [Homogeneous equality](https://ghc.serokell.io/dh#homogeneous-equality) | Pending | Not implemented | The Core equality `~#` keeps the kind `forall k1 k2. k1 -> k2 -> CONSTRAINT ZeroBitRep`. | L7 |
| [Promote classes](https://ghc.serokell.io/dh#promote-classes) | Pending | Partial | A method at a known instance reduces in a type. A method that gets its dictionary from a constraint does not. | `NativeMultiParamMethodOpenEq`, `NativeTableLocalInstance`; L5 |
| [Function promotion](https://ghc.serokell.io/dh#function-promotion) | Pending | Implemented | Structural functions (including mutual indexed SCCs and sub-pattern recursion), Prelude list functions, lambdas, imported instance methods, bare and `-O1` imported 0-ary top-level constants, functions returning dependent pairs, and closed calls over `Int`, `Word`, and `Integer` reduce in types. Boundary: imported 0-ary constants require provider `-O1` unfoldings and withheld bodies stay opaque `TermVarTy`; uncertified helpers (L2) and unverified user rewrite rules (L4) stay opaque. | `NativeSourceTable`, `NativeStructuralCountdown`, `NativeMutualLargeElimData`, `DepPairInType`, `BareTopLevelConstant`, `BareTopLevelConstantImported`, `RoadmapFunctionPromotionBrokenConstant`, `RoadmapFunctionPromotionBrokenImportedConstant`, `TopLevelConstantTypeMismatch`; L2, L4, L6 |
| [Data family promotion](https://ghc.serokell.io/dh#data-family-promotion) | Pending | Partial | Data-instance constructors promote. A dependent match on a retained data-family value does not refine the types. | `NativeDataFamilyPromotion`, `NativeDataFamilyNewtypeExistential` |
| [Closed term evaluator](https://ghc.serokell.io/dh#closed-term-evaluator) | Pending | Implemented | The card example works. Closed calls over `Natural`, `Char`, `Bool`, `Int`, `Word`, `Integer` (`'IS`, `'IP`, `'IN`), `Double`, `Float`, `fromIntegral`, numeral-first `List Int` equalities, lists, boxed data, and certified guard or `if` `Num` instances evaluate. Boundary: arbitrary uncertified `Num` instances remain outside closed evaluation (L6). | `NativeClosedLength`, `NativeSameModuleClosedEvalRun`, `NativeClosedLists`, `RoadmapClosedTermEvaluator`, `RoadmapClosedTermEvaluatorBrokenWord`, `RoadmapClosedTermEvaluatorBrokenInteger`, `RoadmapClosedTermEvaluatorBrokenNumeralFirst`, `RoadmapClosedTermEvaluatorBrokenFromIntegral`, `DependentPromotedLiterals`; L6 |
| [Open term evaluator](https://ghc.serokell.io/dh#open-term-evaluator) | Pending | Implemented | The card example `id a`, open list equations, mutual indexed SCCs, term-only imported callees, imported instance methods (`bimap`/`fmap`/`foldr`), bare and `-O1` imported 0-ary constants, and sub-pattern recursion reduce. With rewrite rules on (`-O1`, `-O2`), GHC trusts boot-library rules and equationally verified user rules, and refuses an unverified user rule that can change a call (L4). Boundary: imported 0-ary top-level constants without provider `-O1` unfoldings or with withheld bodies stay opaque `TermVarTy` indices (L6), and non-total or uncertified bindings stay opaque (T1). | `NativeOpenIdentity`, `NativeOpenMap`, `RoadmapOpenTermEvaluator`, `BareTopLevelConstant`, `BareTopLevelConstantImported`, `VerifiedUserRulesLocal`, `VerifiedUserRulesImported`; L4, T1 |
| [Type-level lambdas](https://ghc.serokell.io/dh#type-level-lambdas) | Pending | Implemented | The card example needs `Map :: (a %U -> b) -> ...` or no kind signature. Proposal #242 makes an unannotated higher-order arrow matchable. | `NativeTypeLambda`, `NativeTypeLambdaEta`, `NativeTypeLambdaCaptureU` |
| [Type-level let-bindings](https://ghc.serokell.io/dh#type-level-let-bindings) | Pending | Implemented |  | `NativeTypeLet`, `NativeTypeLetParamSynonym` |
| [Type-level case-expressions](https://ghc.serokell.io/dh#type-level-case-expressions) | Pending | Implemented | A case on a rigid variable stays stuck. | `NativeTypeCase`, `NativeTypeCaseScopedResult` |
| [Clean up the language](https://ghc.serokell.io/dh#clean-up-the-language) | Pending | Partial | Aggregate. Visible forall is partial. | See the subtasks |
| [Dependency analysis](https://ghc.serokell.io/dh#dependency-analysis) | Accepted | Implemented | A type declaration can use a term function that the module defines later. | `NativeSourceTable`, `NativeStagedCalleeTable`, `T12088a` |
| [Existential quantification](https://ghc.serokell.io/dh#existential-quantification) | Pending | Implemented | `exists` types (including multi-binder and interleaved `exists`/`/\`) with implicit packing, `Pack`, `withEvidence`, lazy implicit opening of qualified pairs `C /\ t` across applications, tuples, lists, `if` conditions, `case` scrutinees/patterns (constructors and literals), singleton non-recursive `let` RHSs, function equations, lambdas, and `foreach`+`exists` ambiguity checking work. Unused parameters are not opened eagerly. | `NativeExistsQualifiedPack`, `NativeExistsQualifiedOpen`, `NativeExistsQualifiedOpenFail`, `NativeExistsTierB`, `NativeExistsTierBFail`, `NativeExistsInferredResult`, `NativeExistentialSource`, `RoadmapExistentialQuantification`, `RoadmapExistentialQuantificationBroken` |
| [Unsaturated type families](https://ghc.serokell.io/dh#unsaturated-type-families) | Accepted | Implemented | Matchability uses modifier syntax (`%M`, `%U`, `%m`). An unannotated higher-order arrow in a kind signature is matchable, as Proposal #242 requires. | `NativeUnsaturatedFamily`, `NativeLaterMatchability`, `NativeMatchabilityPolyFamily` |
| [Constrained type families](https://ghc.serokell.io/dh#constrained-type-families) | Pending | Implemented | An associated family at a type without a class instance is rejected. | `NativeConstrainedFamily`, `NativeStandaloneConstrainedFamily`, `NativeConstrainedFamOmitPremise` |
| [Modifiers syntax](https://ghc.serokell.io/dh#modifiers-syntax) | Completed | Upstream completed |  | `Modifiers` |
| [Standalone kind signatures](https://ghc.serokell.io/dh#standalone-kind-signatures) | Completed | Upstream completed |  | `saks001` |
| [Deprecate CUSKs](https://ghc.serokell.io/dh#deprecate-cusks) | Accepted | Implemented | `-XCUSKs` emits a deprecation warning that suggests `-XStandaloneKindSignatures`, `-XNoCUSKs` stays silent, and `-Wcusks` is part of `-Wcompat`. Boundary: deprecation warns without removing CUSKs; `Haskell98` and `Haskell2010` keep CUSKs on for compatibility, while `GHC2021`, `GHC2024` and `DependentTypes` keep them off (E2). | `CuskWarning`, `CuskWarningDefault`, `CuskWarningCompat`, `RoadmapDeprecateCusksCompat`, `RoadmapDeprecateCusksFlag`, `RoadmapDeprecateNoCusksFlag`; E2 |
| [Invisible type arguments](https://ghc.serokell.io/dh#invisible-type-arguments) | Completed | Upstream completed |  | `Vta1`, `T17594a` |
| [Invisible binders in types](https://ghc.serokell.io/dh#invisible-binders-in-types) | Completed | Upstream completed |  | `T22560a` |
| [Invisible binders in functions](https://ghc.serokell.io/dh#invisible-binders-in-functions) | Completed | Upstream completed |  | `T17594a` |
| [Invisible binders in constructors](https://ghc.serokell.io/dh#invisible-binders-in-constructors) | Completed | Upstream completed | `@a` binders in pattern synonyms (GHC #27642) are not implemented here either. | `TyAppPat_Existential` |
| [Visible type applications](https://ghc.serokell.io/dh#visible-type-applications) | Completed | Upstream completed |  | `Vta1` |
| [Visible kind applications](https://ghc.serokell.io/dh#visible-kind-applications) | Completed | Upstream completed |  | `T12045a` |
| [Syntactic unification](https://ghc.serokell.io/dh#syntactic-unification) | Accepted | Implemented | `Int -> Bool`, `foreach` and `∏` work as term-syntax arguments, and structural index unification works across retained indices, promoted constructors, and opaque `TermVarTy` constants (including imported 0-ary constants). Boundaries: `exists` and `some` need the `type` herald in term syntax, a type outside an argument position stays a parse error per upstream #24159, `HsExpr` and `HsType` remain separate internal ASTs (#25121), and index unification excludes higher-order Miller pattern unification and reduction beyond open or closed evaluation (E3). | `NativeProposal378PatternsAndT2T`, `NativeTermSomeExists`, `NativeForallTypeArgument`, `RoadmapSyntacticUnification`; E3 |
| [Namespace management](https://ghc.serokell.io/dh#namespace-management) | Accepted | Implemented | Namespaced fixity declarations, namespaced `WARNING` pragmas and the `data` herald in types work. | `T14032a`, `T24396`, `NativeDataHeraldInTypes` |
| [Pun warnings](https://ghc.serokell.io/dh#pun-warnings) | Accepted | Implemented | `-Wpun-bindings` and `-Wpun-uses` (Proposal #765). | `ToplevelPunBindings`, `PunUses` |
| [Namespace-specified imports](https://ghc.serokell.io/dh#namespace-specified-imports) | Completed | Upstream completed |  | `T25899b` |
| [No list or tuple puns](https://ghc.serokell.io/dh#no-list-or-tuple-puns) | Completed | Upstream completed | `DependentTypes` does not imply `NoListTuplePuns` (E1). | `ListTuplePunsSuccess1` |
| [Visible forall](https://ghc.serokell.io/dh#visible-forall) | Pending | Partial | Aggregate. Kinds, functions and GADTs work. Pattern synonyms and class methods do not. | See the subtasks |
| [Visible forall in kinds](https://ghc.serokell.io/dh#visible-forall-in-kinds) | Completed | Upstream completed |  | `T16326_Compile1` |
| [Required type arguments](https://ghc.serokell.io/dh#required-type-arguments) | Completed | Upstream completed |  | `T22326_idv`, `T23738_basic` |
| [Visible class variables](https://ghc.serokell.io/dh#visible-class-variables) | Pending | Not implemented | The method header `bitSize b :: Int` (Proposal #267) is a parse error. The workaround with an equality constraint works. | None; provisional spec: [specs/visible-class-variables.md](specs/visible-class-variables.md) |
| [Visible forall in GADTs](https://ghc.serokell.io/dh#visible-forall-in-gadts) | Completed | Upstream completed |  | `T25127_data` |
| [Visible forall in pattern synonyms](https://ghc.serokell.io/dh#visible-forall-in-pattern-synonyms) | Pending | Not implemented | GHC rejects `pattern P :: forall a -> a -> T a` with `pattern P a x = MkT a x`. | None; provisional spec: [specs/vdq-pattern-synonyms.md](specs/vdq-pattern-synonyms.md) |
| [Visibility coercions](https://ghc.serokell.io/dh#visibility-coercions) | Completed | Upstream completed | Coercing between matchable (`@M`) and unmatchable (`@U`) function types fails because matchability equality is nominal (`CoerceToVDQ` is marked `expect_fail`; M1). Coercion works when both sides share `@U`. | `RoadmapVisibilityCoercions`, `CoerceToVDQUnmatchable`; M1 |
| [Nested quantification in GADTs](https://ghc.serokell.io/dh#nested-quantification-in-gadts) | Accepted | Implemented | `forall`, `forall ->` and contexts can follow fields in a prefix constructor. Existential and required `forall` binders and equality contexts can also follow a `foreach` field. A class constraint after a field, a late type variable in the result type, and a prefix context or existential with a telescope are not supported yet (C1). | `NativeAlternatingBinders`, `NativeInterleavedForEachForall`, `GadtNestedContextStockOk`, `RetainedFieldExistential`; C1 |
| [Embed types](https://ghc.serokell.io/dh#embed-types) | Completed | Upstream completed |  | `T22326_idv` |
| [Term variable capture](https://ghc.serokell.io/dh#term-variable-capture) | Completed | Upstream completed | Under `DependentTypes`, a name that is a term variable refers to the term in a type, as Proposal #378 specifies. | `T22513a` |
| [No star kind syntax](https://ghc.serokell.io/dh#no-star-kind-syntax) | Completed | Upstream completed |  | `RoadmapNoStarKindSyntax` |
| [The forall keyword](https://ghc.serokell.io/dh#the-forall-keyword) | Completed | Upstream completed |  | `T20609` |
| [The tilde operator](https://ghc.serokell.io/dh#the-tilde-operator) | Completed | Upstream completed |  | `RoadmapTheTildeOperator` |
| [The dot type operator](https://ghc.serokell.io/dh#the-dot-type-operator) | Completed | Upstream completed |  | `RoadmapTheDotTypeOperator` |
| [Whitespace-sensitive operators](https://ghc.serokell.io/dh#whitespace-sensitive-operators) | Completed | Upstream completed |  | `RoadmapWhitespaceSensitiveOperators` |
| [Unify type and kind variables](https://ghc.serokell.io/dh#unify-type-and-kind-variables) | Completed | Upstream completed |  | `InferDependency`, `KindLevels` |
| [Unify types and kinds](https://ghc.serokell.io/dh#unify-types-and-kinds) | Completed | Upstream completed |  | `Dep1`, `KindEqualities` |

## Open work

These entries in [IMPLEMENTATION-NOTES.md](IMPLEMENTATION-NOTES.md) record
the main open and partial limitations:

- **L1**: a constructor with an equality context after a retained field, or
  with one retained field, cannot be promoted (universal promotion).
- **L2**: implemented; checked equations for a function that calls an
  uncertified helper are published on its opaque head `U:f` while closed
  calls still run `ClosedEval` first (function promotion).
- **L3**: implemented; a saturated call of a top-level function without
  checked equations is accepted as a retained argument via `U:f`
  (dependent products).
- **L4**: implemented for the rules of the boot libraries; a user rule that
  can change a call is still refused (open term evaluator, function
  promotion).
- **L5**: a class method does not reduce in a type when it gets its
  dictionary from a constraint (promote classes).
- **L6**: closed calls over `Int`, `Word`, `Integer` (`'IS`, `'IP`, `'IN`),
  `Double`, `Float`, `fromIntegral`, numeral-first `List Int` equalities,
  certified `if` `Num` instances, bare and `-O1` imported 0-ary top-level
  constant unfolding, and calls returning dependent pairs compute in types;
  imported 0-ary constants without provider `-O1` unfoldings or with withheld
  bodies stay opaque `TermVarTy`, and arbitrary uncertified `Num` instances
  remain open (function promotion, promote literals).
- **L7**: the Core equality is heterogeneous (homogeneous equality, dependent
  Core language).

These gaps have no entry yet:

- `UNPACK` on retained `foreach` fields (ordinary fields of retained
  constructors unpack; dependent products, dependent sums).
- A dependent match on a retained data-family value (data family promotion).
- Large `Integer` (`IP`/`IN`), fractional, `Text`, and polymorphic literals,
  and unlifted kinds (promote literals, promote unboxed types).
- Implicit opening of a qualified pair `C /\ t` (existential quantification).
- Visible forall in pattern synonyms and in class methods. Provisional specs:
  [visible forall in pattern synonyms](specs/vdq-pattern-synonyms.md) and
  [visible class variables](specs/visible-class-variables.md). Each needs a
  GHC proposal before it becomes part of the language.
