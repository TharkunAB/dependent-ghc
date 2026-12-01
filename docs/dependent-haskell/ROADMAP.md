# Dependent Haskell roadmap status

This page gives the status of this GHC fork against the
[Dependent Haskell roadmap](https://ghc.serokell.io/dh) of Serokell. The
roadmap has 55 cards. The status is for 2026-12-01 and commit `6f2f019a75`
of the branch `dependent-haskell`.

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

Summary: of the 30 cards that upstream does not mark completed, 9 are
Implemented, 18 are Partial and 3 are Not implemented. The other 25 cards are
Upstream completed.

## Status

| Card | Upstream status | Fork status | Note | Evidence |
| --- | --- | --- | --- | --- |
| [Dependent Haskell](https://ghc.serokell.io/dh#dependent-haskell) | Pending | Partial | Aggregate. The card example `index :: foreach (xs :: List a) -> Fin (length xs) -> a` works with a static list and a run-time list. | `NativeUserGuideSnippets`, `NativeProposal378Quantifiers`, `RoadmapDependentHaskell` |
| [Dependent retained quantifiers](https://ghc.serokell.io/dh#dependent-retained-quantifiers) | Pending | Partial | Aggregate of dependent products and dependent sums. | See the subtasks |
| [Dependent products](https://ghc.serokell.io/dh#dependent-products) | Pending | Partial | `foreach` arguments, dependent matches and `foreach` callbacks work. An argument cannot be a call of a function without checked equations. | `NativeAbsurdForEachCoverage`, `NativeLinearForEachAndExtendedLet`, `NativeIndexedFin`; L3 |
| [Dependent sums](https://ghc.serokell.io/dh#dependent-sums) | Pending | Partial | `some` types, `Pair` and refinement on a match work. A nested dot projection of a dependent field, such as `b.inner.letters`, does not. | `NativeScopedSumMatch`, `NativeGadtRetainedSum`, `NativeParamDependentRecordUpdate`; [PROPOSAL-378.md](PROPOSAL-378.md) (`#282` row) |
| [Dependent Core language](https://ghc.serokell.io/dh#dependent-core-language) | Pending | Partial | Native dependent Core passes Core Lint, STG Lint and Cmm Lint at `-O2`. No typing rules are written down. The Core equality is heterogeneous. | `NativeDepFunUnfolding`, `NativeSimplifier`, `NativeHomogeneousGadtBinders`; L7 |
| [Universal promotion](https://ghc.serokell.io/dh#universal-promotion) | Pending | Partial | Aggregate of the five promotion cards. All five are partial. | See the subtasks |
| [Promote literals](https://ghc.serokell.io/dh#promote-literals) | Pending | Partial | `Natural`, `Char`, `Symbol` and `Int` numerals promote, and numerals at a user type through its `Num` instance. A string literal at kind `String` is the promoted list of its characters. `Integer` literals, fractional literals and polymorphic literals do not. | `NativeIntLiterals`, `NativeAutoNumLiterals`, `NativeNumeralGhci`, `NativeStringLiteralKind` |
| [Promote Char](https://ghc.serokell.io/dh#promote-char) | Completed | Upstream completed |  | `T11342a` |
| [Promote Natural](https://ghc.serokell.io/dh#promote-natural) | Completed | Upstream completed |  | `T10776` |
| [Promote unboxed types](https://ghc.serokell.io/dh#promote-unboxed-types) | Pending | Partial | A constructor with an `Int` field promotes, and a family can match `I# 3#`. `Integer` and `Text` literals and unlifted kinds, such as `(x :: Int#)`, do not work. | `NativeUnboxedTupleAndCharPrim` |
| [Homogeneous equality](https://ghc.serokell.io/dh#homogeneous-equality) | Pending | Not implemented | The Core equality `~#` keeps the kind `forall k1 k2. k1 -> k2 -> CONSTRAINT ZeroBitRep`. | L7 |
| [Promote classes](https://ghc.serokell.io/dh#promote-classes) | Pending | Partial | A method at a known instance reduces in a type. A method that gets its dictionary from a constraint does not. | `NativeMultiParamMethodOpenEq`, `NativeTableLocalInstance`; L5 |
| [Function promotion](https://ghc.serokell.io/dh#function-promotion) | Pending | Partial | Structural functions, Prelude list functions, lambdas and closed calls over `Int` reduce in types. Top-level constants do not (L6). | `NativeSourceTable`, `NativeStructuralCountdown`, `NativeMutualLargeElimData`; L4, L6 |
| [Data family promotion](https://ghc.serokell.io/dh#data-family-promotion) | Pending | Partial | Data-instance constructors promote. A dependent match on a retained data-family value does not refine the types. | `NativeDataFamilyPromotion`, `NativeDataFamilyNewtypeExistential` |
| [Closed term evaluator](https://ghc.serokell.io/dh#closed-term-evaluator) | Pending | Partial | The card example works. Closed calls over `Natural`, `Char`, `Bool`, `Int`, lists and boxed data evaluate. `Word` and `Integer` arguments and results do not (L6). | `NativeClosedLength`, `NativeSameModuleClosedEvalRun`, `NativeClosedLists`; L6 |
| [Open term evaluator](https://ghc.serokell.io/dh#open-term-evaluator) | Pending | Partial | The card example `id a` and open list equations reduce. With rewrite rules on (`-O1`, `-O2`), the equations of `map` and `(++)` work, because GHC trusts the rules of the boot libraries; a user rule that can change a call is refused (L4). | `NativeOpenIdentity`, `NativeOpenMap`; L4 |
| [Type-level lambdas](https://ghc.serokell.io/dh#type-level-lambdas) | Pending | Implemented | The card example needs `Map :: (a %U -> b) -> ...` or no kind signature. Proposal #242 makes an unannotated higher-order arrow matchable. | `NativeTypeLambda`, `NativeTypeLambdaEta`, `NativeTypeLambdaCaptureU` |
| [Type-level let-bindings](https://ghc.serokell.io/dh#type-level-let-bindings) | Pending | Implemented |  | `NativeTypeLet`, `NativeTypeLetParamSynonym` |
| [Type-level case-expressions](https://ghc.serokell.io/dh#type-level-case-expressions) | Pending | Implemented | A case on a rigid variable stays stuck. | `NativeTypeCase`, `NativeTypeCaseScopedResult` |
| [Clean up the language](https://ghc.serokell.io/dh#clean-up-the-language) | Pending | Partial | Aggregate. Existential quantification, CUSK deprecation and visible forall are partial. | See the subtasks |
| [Dependency analysis](https://ghc.serokell.io/dh#dependency-analysis) | Accepted | Implemented | A type declaration can use a term function that the module defines later. | `NativeSourceTable`, `NativeStagedCalleeTable`, `T12088a` |
| [Existential quantification](https://ghc.serokell.io/dh#existential-quantification) | Pending | Partial | `exists` types with implicit packing, `Pack` and `withEvidence` work. Inference does not open a qualified pair `C /\ t`. | `NativeExistsQualifiedPack`, `NativeExistsInferredResult`, `NativeExistentialSource` |
| [Unsaturated type families](https://ghc.serokell.io/dh#unsaturated-type-families) | Accepted | Implemented | Matchability uses modifier syntax (`%M`, `%U`, `%m`). An unannotated higher-order arrow in a kind signature is matchable, as Proposal #242 requires. | `NativeUnsaturatedFamily`, `NativeLaterMatchability`, `NativeMatchabilityPolyFamily` |
| [Constrained type families](https://ghc.serokell.io/dh#constrained-type-families) | Pending | Implemented | An associated family at a type without a class instance is rejected. | `NativeConstrainedFamily`, `NativeStandaloneConstrainedFamily`, `NativeConstrainedFamOmitPremise` |
| [Modifiers syntax](https://ghc.serokell.io/dh#modifiers-syntax) | Completed | Upstream completed |  | `Modifiers` |
| [Standalone kind signatures](https://ghc.serokell.io/dh#standalone-kind-signatures) | Completed | Upstream completed |  | `saks001` |
| [Deprecate CUSKs](https://ghc.serokell.io/dh#deprecate-cusks) | Accepted | Partial | `-Wcusks` is part of `-Wcompat` and suggests a standalone kind signature. CUSKs stay on in `Haskell98` and `Haskell2010` for compatibility. They are off in `GHC2021`, `GHC2024` and under `DependentTypes`. | `CuskWarning`, `CuskWarningDefault`, `CuskWarningCompat`, `RoadmapDeprecateCusksCompat` |
| [Invisible type arguments](https://ghc.serokell.io/dh#invisible-type-arguments) | Completed | Upstream completed |  | `Vta1`, `T17594a` |
| [Invisible binders in types](https://ghc.serokell.io/dh#invisible-binders-in-types) | Completed | Upstream completed |  | `T22560a` |
| [Invisible binders in functions](https://ghc.serokell.io/dh#invisible-binders-in-functions) | Completed | Upstream completed |  | `T17594a` |
| [Invisible binders in constructors](https://ghc.serokell.io/dh#invisible-binders-in-constructors) | Completed | Upstream completed | `@a` binders in pattern synonyms (GHC #27642) are not implemented here either. | `TyAppPat_Existential` |
| [Visible type applications](https://ghc.serokell.io/dh#visible-type-applications) | Completed | Upstream completed |  | `Vta1` |
| [Visible kind applications](https://ghc.serokell.io/dh#visible-kind-applications) | Completed | Upstream completed |  | `T12045a` |
| [Syntactic unification](https://ghc.serokell.io/dh#syntactic-unification) | Accepted | Partial | `Int -> Bool`, `foreach` and `∏` work as term-syntax arguments. `exists` and `some` need the `type` herald. A type in any other term position is a parse error, not a type error. | `NativeProposal378PatternsAndT2T`, `NativeTermSomeExists`, `NativeForallTypeArgument` |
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
- **L2**: a function whose equation calls a function without checked
  equations gets no table; under investigation (function promotion).
- **L3**: a retained argument cannot be a call of a function without checked
  equations (dependent products).
- **L4**: implemented for the rules of the boot libraries; a user rule that
  can change a call is still refused (open term evaluator, function
  promotion).
- **L5**: a class method does not reduce in a type when it gets its
  dictionary from a constraint (promote classes).
- **L6**: closed calls over `Int` (including a nullary `Int` constant as an
  argument) compute in types; bare top-level constants in signatures,
  algebraic constants in open calls, `Word` and `Integer` are still open
  (function promotion, closed term evaluator).
- **L7**: the Core equality is heterogeneous (homogeneous equality, dependent
  Core language).

These gaps have no entry yet:

- A nested dot projection of a dependent field (dependent sums).
- A dependent match on a retained data-family value (data family promotion).
- `Integer`, fractional and polymorphic literals (promote literals, promote
  unboxed types).
- Implicit opening of a qualified pair `C /\ t` (existential quantification).
- `exists` and `some` without the `type` herald in term syntax (syntactic
  unification).
- Top-level constants in types (function promotion).
- Visible forall in pattern synonyms and in class methods. Provisional specs:
  [visible forall in pattern synonyms](specs/vdq-pattern-synonyms.md) and
  [visible class variables](specs/visible-class-variables.md). Each needs a
  GHC proposal before it becomes part of the language.
