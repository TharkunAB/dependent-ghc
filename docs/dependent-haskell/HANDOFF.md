# Syntactic unification handoff

**Status (2026-12-06): Parked, waiting on upstream GHC #25121 decisions.**
The branch is `syntactic-unification` in `TharkunAB/dependent-ghc`. It merges
`dependent-haskell` (`3d21de8fc5`) at `095a29219b` (strictly fast-forward from
`ad7147f9c8`) and completes all non-breaking `#24159` and `#25121` alignments
(`44` matching and `16` mismatching comparisons in `T25121_status`, `.hi`-free).
Stage 2 (`-O1`), Haddock, and all GHC API test consumers compile and pass the
focused, renamer, required-type-argument, printer, GHC API, and dependent
suites. This branch has not yet passed the complete GHC testsuite.

## Why this branch is parked (upstream decision blockers)

Every remaining mismatch in `T25121_status` (detailed in [Roadmap gap](#roadmap-gap)
below) requires a public `Language.Haskell.Syntax` or GHC API breaking change
that only pays off once upstream GHC `#25121` settles the merged AST design:

1. **Promotion tick representation (`7` mismatches):** Upstream `#25121` has not
   settled whether ticks use a dedicated `HsPromoted` wrapper or `PromotionFlag`
   plus `EpToken "'"` fields directly on `HsVar`, `ExplicitList`, and
   `ExplicitTuple`. Changing those constructors now would break GHC API and
   ExactPrint consumers twice if upstream picks the other form.
2. **Wildcard and tuple-section wrappers (`3` mismatches):** Aligning
   `HsAppKindTy`, `HsKindSig`, and `HsExplicitTupleTy` with `HsWildCardBndrs`
   and `HsTupArg` + `Boxity` changes core `Language.Haskell.Syntax` constructor
   arities while wildcard scope and tuple-section semantics still differ between
   types and terms.
3. **Polymorphic `IsPass p` `HsType` helpers (`3` mismatches):** Setting
   `XOpTy GhcTc` and `XFunTy GhcTc` to `DataConCantHappen` narrows public
   `GHC.Hs.Utils` builders (`nlHsFunTy`, `mkHsOpTy`, `nlHsAppKindTy`,
   `nlHsTyConApp`) away from unconstrained `IsPass p =>`.
4. **Expression-renamer metadata (`2` mismatches) and recursive AST identity (`1` mismatch):**
   `Fixity` on `XOpApp GhcRn`, `Maybe HsAppTypeSource` on `XAppTypeE GhcRn`,
   and `LHsExpr` vs `LHsType` in `XUntypedSplice GhcRn` depend directly on how
   renaming and the merged `HsExpr`/`HsType` type are structured.

**When to resume or merge:**
- Resume `#25121` AST alignment once upstream GHC settles items (1)–(2).
- The 22 existing commits on this branch are `.hi`-free and non-breaking, so
  they can be rebased onto `dependent-haskell` and verified through the complete
  GHC testsuite independently whenever the `#24159` reflected `TypeRep` RHS
  forms are needed.

## What works from source

With `DependentTypes`, a checked `TypeRep` result can reflect a function
type written directly in a declaration body, a grouped conditional arm,
a checked expression form (`case`, `\case`, `MultiWayIf`, `let`, records,
lists, tuples), or a present field of a checked boxed tuple section. The
conditional can return an ordinary representation value in its other arm.
Expression signatures that name `TypeRep` (including through type
synonyms) remain expression signatures inside checked `TypeRep` contexts,
while genuine kind signatures such as `(Int -> Bool) :: Type` still lower
to kind-annotated type operands.

```haskell
{-# LANGUAGE DependentTypes #-}
import Type.Reflection (TypeRep)

example :: TypeRep (Int -> Bool)
example = Int -> Bool

pick :: Bool -> TypeRep (Int -> Bool) -> TypeRep (Int -> Bool)
pick useDefault existing =
  if useDefault then (Int -> Bool) else existing
```

The source-hidden client also checks guarded equations, both directions
of the conditional, and laziness of the unused branch. Writing
`(Bool -> Int)` where `TypeRep (Int -> Bool)` is expected fails with
GHC-83865. Keep parentheses in conditional arms, local `let` bindings, and
`case`-arm `where` clauses. Allowing an unparenthesized arrow in conditional
arms steals the view arrow from `f p (if p then not else id -> x) = x`, and
allowing it in local `let` bindings or `case`-arm `where` clauses breaks
layout closing before `->` in pattern guards and view patterns.

| Commit | Change and evidence |
| --- | --- |
| `10e9c2c07d`, `f3638c4cdd`, `6336fbdcd5` | Bare type syntax in ordinary and guarded declaration bodies and untyped expression quotes. Happy reported 1,055 rules, 1,848 states and no conflicts. All 31 selected grammar regressions passed. |
| `cff5f1b1d1`, `bd4b4db4d5`, `c203baadac` | Shared arrow-modifier traversal, guide updates and shared ExactPrint traversal. Seven printer inputs preserved their source bytes and annotated trees. |
| `d880eea19e` | The renamer builds an equal-precedence left-associative source type chain once. At 1,024 operators, renaming and typechecking allocated 182,466,448 bytes before and 53,106,480 after. Whole-process allocation fell 35.2%. The right-associative control allocated 0.26% more during renaming and typechecking. The registered performance test needs a matching performance baseline to enforce its tolerance. |
| `bc5b307cac` | Checked conditional operands. Five registered cases passed. The source-hidden client passed at `-O0` and `-O2` with Core and STG lint. Ordinary hole diagnostics and a custom `ifThenElse` were checked separately. |
| `2e8ba5b0fb` | Renamed and typechecked `ExprWithTySig` carry the written `::` or `∷` token, as `HsKindSig` does. Clients constructing this node must supply a `TokDcolon`. Use `noAnn` for generated syntax. Verified on Stage 2 (`-O1`) with `haddock`, `check-ppr`, `check-exact`, `count-deps`, `dump-decls`, `ExprSigToken`, and `T25121_status` (36 matching, 24 mismatching). |
| `828f2d23fe` | Preserve the colon in an unadorned retained type pattern. Verified on Stage 2 (`-O1`) via `ExprSigToken` across both source spellings. |
| `f94c63ff8e` | Share rendering of an empty, singleton, or multiple-constraint context between `HsQual` and `HsQualTy`. Compiled cleanly on Stage 2 (`-O1`). Verified across `() =>`, singleton, and multiple constraints in both `GhcPs` and `GhcRn`, ASCII and Unicode (`⇒`), normal and `-dppr-debug` modes; output is byte-for-byte identical to `dependent-haskell@3d21de8fc5`. |
| `095a29219b` | Merge `dependent-haskell` (`3d21de8fc5`) into `syntactic-unification` with zero conflicts. |
| `b7d3b60e32` | Parameterize declaration RHS grammar rules in `compiler/GHC/Parser.y` so top-level, class, instance, and pattern-synonym `where` declarations parse `exp2`, while local `let` binding groups and `case`-alternative `where` clauses parse `exp` and still close via layout before `->`. Happy reports 1,080 rules, 1,889 states, and 0 conflicts. Restored Stage 1 self-hosting (`GHC.IfaceToCore`) and added `RhsLayoutArrows`. |
| `9fd0ee5d4b` | Align `XPar (GhcPass _)` with `XParTy (GhcPass _)` so renamed and typechecked `HsPar` nodes carry `(EpToken "(", EpToken ")")` tokens. Thread tokens through renaming, `splitHsApps`/`EPar`/`rebuildHsApps`, `expr_to_type`, and `type_to_retained_expr`, preserve `HsParTy` tokens in `GHC.Rename.HsType`, and keep `ParPat` tokens on retained type patterns. Updates `T25121_status` to 38 matching and 22 mismatching and adds `ExprParToken`. |
| `0709e7a284` | Store the located `LHsExpr GhcRn` in `XUntypedSplice GhcRn` (matching `XSpliceTy GhcRn`), change unused `XSpliceTy GhcTc` to `DataConCantHappen`, and share `pprHsUntypedSpliceRn` across `HsExpr`, `HsType`, and `Pat`. Updates `T25121_status` to 39/21 (with `X(UntypedSplice) @GhcRn` now differing only in `HsExpr` vs `HsType`) and adds `UntypedSpliceLoc`. |
| `a8573266a8` | Align unused `HsType GhcTc` extension fields (`XForAllTy`, `XQualTy`, `XStarTy`, `XExplicitTupleTy`, `XWildCardTy`) with `HsExpr GhcTc` per `Note [NoGhcTc]` without changing polymorphic GHC API helper signatures. Updates `T25121_status` to 44 matching and 16 mismatching. |
| `fa535769db` | Keep `ExprWithTySig` nodes whose signature names `Type.Reflection.TypeRep` (including through type synonyms) as expression signatures in `isUnadornedTypeExpr`, and propagate expected `TypeRep` component types into present fields of checked boxed tuple sections in `tcExpr`. Adds `ReflectedExprForms` and four negative regression tests (`ReflectedSigWrong`, `ReflectedSigInnerWrong`, `ReflectedTupleSectionWrong`, `ReflectedTupleSectionInferWrong`) and updates the user guide. |

## Build and verify

Use the [GHC build prerequisites](../../README.md#building--installing).
The bootstrap here used GHC 9.14.1 and Happy 2.1.7. The fork of
`binary` publishes the required gitlink
`4cc3fe29c8b7a0db036b1fa8aea9b3f7ec7e0238`.

```sh
git clone --branch syntactic-unification --single-branch https://github.com/TharkunAB/dependent-ghc.git
cd dependent-ghc
git config submodule.libraries/binary.url https://github.com/haskell/binary.git
git submodule update --init --recursive
./boot
GHC=ghc-9.14.1 ./configure
hadrian/build -j6 --flavour=quick --docs=none \
  'stage1.ghc.ghc.hs.opts += -O1' \
  stage1:lib:ghc stage2:exe:ghc-bin stage2:exe:haddock
```

Build all GHC API consumers against this compiler. Retain the same
optimization setting on subsequent builds. Run the focused suite first.

```sh
hadrian/build -j2 --flavour=quick --docs=none \
  'stage1.ghc.ghc.hs.opts += -O1' test --test-way=normal \
  --only='ReflectedExprForms ReflectedSigWrong ReflectedSigInnerWrong ReflectedTupleSectionWrong ReflectedTupleSectionInferWrong UntypedSpliceLoc ExprParToken ExprSigToken T25121_status ReflectedRhs RhsLayoutArrows ReflectedIfWrong RtaStandaloneArrowWrong ArrowCaseArmAmbiguity PunnedArrowOperandWrong QuotedRequiredArrow LeftAssociativeTypeChain T24559'
```

Verification recorded on `fa535769db` (Stage 2 `-O1`, 286 unfoldings in
`GHC.Core.Type.dyn_hi`):

- Focused suite + `T24559` (`normal`, Stage 2 `ghc`): 18/18 passed
  (`ReflectedExprForms`, `ReflectedSigWrong`, `ReflectedSigInnerWrong`,
  `ReflectedTupleSectionWrong`, `ReflectedTupleSectionInferWrong`,
  `UntypedSpliceLoc`, `ExprParToken`, `ExprSigToken`, `T25121_status`,
  `ReflectedRhs`, `RhsLayoutArrows`, `ReflectedIfWrong`,
  `RtaStandaloneArrowWrong`, `ArrowCaseArmAmbiguity`,
  `PunnedArrowOperandWrong`, `QuotedRequiredArrow`,
  `LeftAssociativeTypeChain`, `T24559`).
- `rename`, `vdq-rta`, `printer`, and `ghc-api` (`normal`): 876/876 passed
  (5 expected failures; `T3103` requires optional `ghc-bignum`).
- `dependent` (`normal`): 1,645/1,645 passed (1 expected failure).
- GHC API tools: `haddock`, `ghc-pkg`, `hsc2hs`, `hp2ps`, `hpc-bin`,
  `runghc`, `unlit`, `check-ppr`, `check-exact`, `count-deps`, and
  `dump-decls` built cleanly; `lint:notes`, `lint:codes`, and
  `lint:whitespace` passed.
- Haddock output on a GADT module with symbolic constructors and both `::`
  and `∷` spellings (verified on `a8573266a8`): 100% (5/5) coverage, local
  links verified, HTML byte-for-byte identical to base in both ASCII and
  `--use-unicode` modes.
- Bidirectional source-hidden interface exchange (`ReflectedRhsProvider` to
  `ReflectedRhs`, verified on `b7d3b60e32`): `-O0 -> -O0`, `-O2 -> -O2`,
  `-O0 -> -O2`, and `-O2 -> -O0` all passed with `-dcore-lint -dstg-lint`.
  The interface format version for user programs is 85.

Before proposing integration into `dependent-haskell`, run the complete GHC
testsuite (including `ghc-bignum` for `T3103`) and compare against
`dependent-haskell`.

Two earlier tooling differences reproduced on the base as well. In
`T24159_type_syntax_th_fail`, GHCi printed `42` where the golden expected
GHC-31244. In `HaddockPromotedTermLinks`, missing boot-library docs and
the spelling of an operator anchor affected the golden. Compare actual
outputs on both compilers if either appears again.

## Roadmap gap

Proposal #281 defines how a term in a required type-argument position is
read as a type. The fork also uses a known `TypeRep` result to check a
type operand. Contexts that must infer an ordinary value still have
their own rules. A punned name can require an explicit `type` herald.
The parser still has distinct term and type productions. The syntax card
remains partial. [Proposal #281](https://ghc-proposals.readthedocs.io/en/latest/proposals/0281-visible-forall.html) · [Roadmap](ROADMAP.md)

For #25121, `HsExpr` and `HsType` remain distinct. The base census has
34 matching and 26 mismatching field comparisons. On `fa535769db`,
`T25121_status` confirms 44 matching and 16 mismatching comparisons. All
remaining 16 mismatches involve public GHC API signature, constructor, or
fork-metadata trade-offs and are held for review:

1. **Promotion ticks and `PromotionFlag` (7 mismatches):** `X(Var)` at
   `GhcPs`/`GhcRn`/`GhcTc` (3), `T(Var)` (1), `X(ExplicitList)` at `GhcPs`
   (1), `T(ExplicitList)` (1), and `X(ExplicitTuple)` at `GhcPs` (1).
   - *Option A:* Wait for upstream #25121 to settle the unified tick
     representation (separate `HsPromoted` wrapper vs `PromotionFlag` +
     `EpToken "'"` on `HsExpr` constructors) so `Language.Haskell.Syntax`
     does not churn twice.
   - *Option B:* Add `PromotionFlag` and `EpToken "'"` to `HsVar`,
     `ExplicitList`, and `ExplicitTuple` now (breaking every GHC API and
     ExactPrint consumer of those constructors).
2. **Wildcard/signature and tuple-argument wrappers (3 mismatches):**
   `T(AppTypeE)` (`HsWildCardBndrs` vs bare `LHsType`), `T(ExprWithTySig)`
   (`HsWildCardBndrs (LHsSigType)` vs bare `LHsKind`), and
   `T(ExplicitTuple)` (`[HsTupArg p]` + `Boxity` vs `PromotionFlag` +
   `[LHsType p]`).
   - *Option A:* Hold until `HsExpr` and `HsType` merge, since changing
     these alters core `Language.Haskell.Syntax` constructor arities and
     types while wildcard scope and tuple-section semantics differ.
   - *Option B:* Wrap `HsAppKindTy`/`HsKindSig` in `HsWildCardBndrs` (and
     unify `HsExplicitTupleTy` with `HsTupArg`) across GHC, Haddock, and
     ExactPrint.
3. **Polymorphic `IsPass p` `HsType` helper constraints (3 mismatches):**
   `X(AppTypeE)` at `GhcTc` (`Type` vs `NoExtField`), `X(OpApp)` at `GhcTc`
   (`DataConCantHappen` vs `NoExtField`), and `X(FunArr)` at `GhcTc`
   (`DataConCantHappen` vs `NoExtField`).
   - *Option A:* Keep `NoExtField` on `XAppKindTy GhcTc`, `XOpTy GhcTc`,
     and `XFunTy GhcTc` so public polymorphic GHC API helpers
     (`nlHsFunTy`, `mkHsOpTy`, `nlHsAppKindTy`, `nlHsTyConApp`) keep their
     unconstrained `IsPass p =>` / `IsSrcSpanAnn p a =>` signatures.
   - *Option B:* Narrow those public helpers to `NoGhcTcPass p ~ p` (or
     `GhcPs`/`GhcRn`) to align `GhcTc` fields (`47/13` in `T25121_status`).
4. **Expression-renamer metadata (2 mismatches):** `X(OpApp)` at `GhcRn`
   (`Fixity` vs `NoExtField`, used by `mkOpAppRn`/`mkNegAppRn` for operator
   fixity resolution) and `X(AppTypeE)` at `GhcRn` (`Maybe HsAppTypeSource`
   vs `NoExtField`, used by this fork to preserve diagnostics for lifted
   type lambdas in `@(...)` arguments).
   - *Option A:* Keep both fields until `HsExpr`/`HsType` share operator
     renaming and `@(...)` type-lambda diagnostics (adding `Fixity` to
     `XOpTy GhcRn` is also possible, but `HsOpTy` already resolves fixity
     during renaming without retaining it).
   - *Option B:* Move `HsAppTypeSource` out of `XAppTypeE GhcRn` (or carry
     both on `HsType GhcRn` as well) at the cost of extra unused fields on
     `HsType GhcRn`.
5. **`HsExpr` vs `HsType` recursive type identity (1 mismatch):**
   `X(UntypedSplice)` at `GhcRn` (`HsUntypedSpliceResult (LHsExpr GhcRn)`
   vs `HsUntypedSpliceResult (LHsType GhcRn)`).
   - No separate action needed; this mismatch closes automatically when
     `HsExpr` and `HsType` merge.

Promotion spelling, wildcard scope, and delimiter locations in type
patterns are observable. Preserve them in any further representation
change.
