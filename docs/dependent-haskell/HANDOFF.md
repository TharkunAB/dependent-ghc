# Syntactic unification handoff

**Updated on 2026-12-06.** The branch is `syntactic-unification` in
`TharkunAB/dependent-ghc`. It merges `dependent-haskell` (`3d21de8fc5`) at
`095a29219b` (strictly fast-forward from `ad7147f9c8`). Stage 2 (`-O1`),
Haddock, and all GHC API test consumers compile and pass the focused,
renamer, required-type-argument, printer, GHC API, and dependent suites.
This branch has not yet passed the complete GHC testsuite.

## What works from source

With `DependentTypes`, a checked `TypeRep` result can reflect a function
type written directly in a declaration body or a grouped conditional arm.
The conditional can return an ordinary representation value in its other arm.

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
  --only='UntypedSpliceLoc ExprParToken ExprSigToken T25121_status ReflectedRhs RhsLayoutArrows ReflectedIfWrong RtaStandaloneArrowWrong ArrowCaseArmAmbiguity PunnedArrowOperandWrong QuotedRequiredArrow LeftAssociativeTypeChain T24559'
```

Verification recorded on `a8573266a8` (Stage 2 `-O1`, 286 unfoldings in
`GHC.Core.Type.dyn_hi`):

- Focused suite + `T24559` (`normal`, Stage 2 `ghc`): 13/13 passed
  (`UntypedSpliceLoc`, `ExprParToken`, `ExprSigToken`, `T25121_status`,
  `ReflectedRhs`, `RhsLayoutArrows`, `ReflectedIfWrong`,
  `RtaStandaloneArrowWrong`, `ArrowCaseArmAmbiguity`,
  `PunnedArrowOperandWrong`, `QuotedRequiredArrow`,
  `LeftAssociativeTypeChain`, `T24559`).
- `rename`, `vdq-rta`, `printer`, and `ghc-api` (`normal`): 876/876 passed
  (5 expected failures; `T3103` requires optional `ghc-bignum`).
- `dependent` (`normal`): 1,640/1,640 passed (1 expected failure).
- GHC API tools: `haddock`, `ghc-pkg`, `hsc2hs`, `hp2ps`, `hpc-bin`,
  `runghc`, `unlit`, `check-ppr`, `check-exact`, `count-deps`, and
  `dump-decls` built cleanly; `lint:notes`, `lint:codes`, and
  `lint:whitespace` passed.
- Haddock output on a GADT module with symbolic constructors and both `::`
  and `∷` spellings: 100% (5/5) coverage, local links verified, HTML
  byte-for-byte identical to base in both ASCII and `--use-unicode` modes.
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
34 matching and 26 mismatching field comparisons. On `a8573266a8`,
`T25121_status` confirms 44 matching and 16 mismatching comparisons. The
remaining 16 mismatches fall into five groups: promotion ticks and flags
on `Var`, `ExplicitList`, and `ExplicitTuple` (7), wildcard/signature and
tuple-argument wrappers on `AppTypeE`, `ExprWithTySig`, and
`ExplicitTuple` (3), polymorphic `IsPass p` `HsType` helper constraints on
`AppKindTy`, `OpTy`, and `FunTy` at `GhcTc` (3), expression-renamer
metadata (`Fixity` on `OpApp`, `Maybe HsAppTypeSource` on `HsAppType`) (2),
and the `HsExpr`/`HsType` distinction inside `X(UntypedSplice) @GhcRn` (1).
Promotion spelling, wildcard scope, and delimiter locations in type
patterns are observable. Preserve them in any further representation
change.
