# System DE compiler handoff

The `system-de` branch includes the dependent Haskell compiler at `85da58eb0a`.
The compiler checkpoint at `a79fd4beba` introduces `LogicalEquality` and checks
multiple recursive hypotheses on user-defined datatypes. A provider can export
a boxed equality at an erased index. A client can demand the witness and use
it with the provider source hidden. This implements part of Liu and Weirich’s
System DE. [Paper correspondence and open rules](docs/dependent-haskell/SYSTEM-DE-MODALITY.md)

The [LogicalEquality proposal draft](docs/dependent-haskell/specs/logical-equality.rst) specifies the full System DE target, the current language fragment, and the planned use of totality evidence. [Implementation notes](docs/dependent-haskell/IMPLEMENTATION-NOTES.md#e5-logical-equality-and-dependent-binders) record the extension and interface rules.

## What runs from source

This provider uses the ordinary `Nat` and `plus` from `dependent-base`. The build flag selects the checked native path for this module. The first function proves the law by induction on a natural that exists at runtime. The second uses that induction at an erased index. GHC checks the two source equations, the lexical predecessor, the fixed parameter, and the nominal family reductions before it emits the boxed result.

```haskell
{-# LANGUAGE DependentTypes, LogicalEquality, ScopedTypeVariables, TypeApplications, TypeOperators #-}
{-# OPTIONS_GHC -fchecked-native-nat-transport #-}
module NativePlusSuccessor (plusSucc) where

import qualified Data.Nat.Dependent as N (Nat(..), plus(..))
import Data.Type.Equality ((:~:)(Refl))
import GHC.TerminationMode (L, reflectEq)

plusSuccLogical :: forall (m %L :: N.Nat). foreach (n %L :: N.Nat) ->
                   N.plus n (N.Succ m) :~: N.Succ (N.plus n m)
plusSuccLogical N.Zero = Refl
plusSuccLogical (N.Succ k) = case plusSuccLogical @m k of Refl -> Refl

plusSucc :: forall (n %L :: N.Nat) (m %L :: N.Nat).
            N.plus n (N.Succ m) :~: N.Succ (N.plus n m)
plusSucc = reflectEq (plusSuccLogical @m n) Refl
```

An ordinary importing module can use the library’s `rewrite`. Its signature records exactly which vector length changes. The test compiles the client with the provider source hidden, observes the heads `17` and `42`, and checks that an unused payload and a lazy tail retain their demand behavior at `-O0` and `-O2`. [Indexed vector](https://github.com/TharkunAB/dependent-libraries/tree/5a89e1cdbf68d0fe2180650f0a06fd1878d98554/dependent-base) · [Self-contained compiler test of the same law](testsuite/tests/ghc-api/nat_induction/NatNativeSuccRight.hs)

```haskell
forward :: forall (n %L :: N.Nat) (m %L :: N.Nat) a.
           Vec a (N.plus n (N.Succ m)) -> Vec a (N.Succ (N.plus n m))
forward xs = rewrite (plusSucc @n @m) xs
```

Other checked examples include right identity and associativity of addition, right identity of append on `[Bool]`, and forward transport through an unmatchable type function. Logical type arguments can flow through a named or explicitly bound higher-rank callback. Logical value arguments can contain finite constructor cases, nonrecursive lets, and fully applied variable lambdas whose operands and result body check. An ordinary function with a logical parameter can still return a partial value. [Boxed associativity](testsuite/tests/ghc-api/nat_induction/NatNativeBoxedAssoc.hs) · [Boxed list proof](testsuite/tests/ghc-api/nat_induction/NatNativeBoxedList.hs) · [Callback tests](testsuite/tests/dependent/should_run/SystemDELogicalCallbacks.sh) · [Finite source expressions](testsuite/tests/dependent/should_run/SystemDELogicalComputedCase.hs)

The tree regression has three parts. The [library](testsuite/tests/ghc-api/nat_induction/InductionTree.hs)
defines polymorphic operations on `Tree a`. The [proof module](testsuite/tests/ghc-api/nat_induction/TreeMirrorSize.hs)
proves `size (mirror t) :~: size t` at a logical index of kind `Tree Bool`.
A [source-hidden client](testsuite/tests/ghc-api/nat_induction/TreeProofClient.hs)
transports a tagged payload and observes its first field. The independent
[Core Lint test](testsuite/tests/ghc-api/nat_induction/StructuralInductionLint.hs)
checks nominal branch evidence and rejects partial or cyclic lemma operands.

## Build and replay

Start with a Linux x86-64 checkout. The recorded build used GHC 9.14.1, Alex 3.5.4.0, Happy 2.1.7, Autoconf, Automake and GCC. The `binary` override supplies pinned commit `4cc3fe29c8` from its GitHub mirror. The branch uses interface suffix 85. Build its libraries together with its compiler.

```sh
git clone --branch system-de --single-branch https://github.com/TharkunAB/dependent-ghc.git
cd dependent-ghc
git config submodule.libraries/binary.url https://github.com/haskell/binary.git
git submodule update --init --recursive
./boot
./configure GHC=ghc-9.14.1
hadrian/build -j6 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' \
  stage1:exe:ghc-bin stage1:lib:ghc stage2:exe:ghc-bin stage2:exe:ghc-pkg
ghc="$PWD/_build/stage1/bin/ghc"
"$ghc" --info
```

From the same directory, run the registrations that cover default `-c`, mixed `--make`, check-only compilation, interface reuse, source-hidden proof clients and diagnostics. The runtime examples below use only the compiler checkout and its boot libraries. [Source producer and standalone tool](docs/dependent-haskell/examples/native-nat-transport/README.md) · [Driver option](docs/users_guide/phases.rst)

```sh
hadrian/build -j6 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' test \
  --test-compiler="$ghc" --test-have-intree-files --test-way=normal \
  --only='SystemDELogicalEqualityGate TreeInduction StructuralInductionLint NatNativeDriver NatNativeRetained NativeNatTransportEntry NatNativeInterface SystemDECheckedReflectEq SystemDELogicalCallbacks SystemDELogicalStructuralCase FiniteLogicalArgument'
```

Two package-database tests build libraries from separate repositories. Their Makefile
needs the package roots (the directories containing `src/`). The
[package-database test script](docs/dependent-haskell/check-package-dbs.sh)
checks the source paths and exports them as absolute paths before Hadrian starts.
The following revisions match the package trees used in the preceding qualification.

```sh
sources=$(mktemp -d)
git clone https://github.com/TharkunAB/dependent-libraries.git "$sources/libraries"
git -C "$sources/libraries" checkout --detach 1033c7be83f71895a85eed33a621146570ae298c
git clone https://github.com/TharkunAB/dependent-plugins.git "$sources/plugins"
git -C "$sources/plugins" checkout --detach 0a81a0913714703f9d44f8ee91df10c98f3d2160
docs/dependent-haskell/check-package-dbs.sh \
  "$sources/libraries/dependent-base" "$sources/plugins/dependent-obs-eq"
```

Pass `--whole` before the two paths to run the full normal-way suite with
the same package roots.

The downstream book, *Programming Language Foundations in Haskell*, and the Showcase use distinct library inputs. The 45 book inputs match book revision `13f35935f4acdc172b93b7160ae02dcf6c6702ff`. Its verification script documents the compiler, library directory and source-path settings. Use `3b3d6e63e9799c550cb864eb2fdaf1b4f0d30b76` of `dependent-libraries` for that run. Use the earlier revision below for the Showcase, which uses `minSize`. [Book library sources](https://github.com/TharkunAB/dependent-libraries/tree/3b3d6e63e9799c550cb864eb2fdaf1b4f0d30b76) · [Showcase](docs/dependent-haskell/Showcase.hs)

```sh
inputs=$(mktemp -d)
git clone https://github.com/TharkunAB/dependent-libraries.git "$inputs/libraries"
git -C "$inputs/libraries" checkout --detach e75265894f5ad2f65646b7d2ac77fb0031dcdc64
DEPENDENT_BASE_DIR="$inputs/libraries/dependent-base" \
  bash docs/dependent-haskell/check-showcase.sh "$ghc" "$("$ghc" --print-libdir)"
```

## Verification

At `a79fd4beba`, the Stage 1 bootstrap compiler passed the extension and
source-hidden interface matrix. The checks include inline logical callbacks,
explicit programmatic mode, rejection of a partial logical argument, and
ordinary demand for a boxed equality. With that same compiler, the tree
client returned `37` at both `-O0` and `-O2`. The native producer rejected
a missing extension, a partial arithmetic helper, and a repeated recursive
child. The arithmetic helper and child checks ran with the debug lint flags
off. The standalone induction checks also distinguish total, partial, and
cyclic lemma operands and finite and uninhabited base fields.

Stage 2 built from the same compiler sources. All 29 registered qualification
tests passed in the normal way, including the native tree client and the Core
induction checks. *Programming Language Foundations in Haskell* passed 43/43.
The Showcase output matched all 650 expected lines.

The whole normal-way GHC suite stopped at the project pause. The last progress
report was 8,000 of 13,142, with two unexpected failures. Both
`DepPluginsPackageDb` and `DepObsEqPackageDb` stopped before compiling their
external package sources. The launch omitted `DEPENDENT_BASE_DIR` and
`DEPENDENT_OBS_EQ_DIR`. The Makefile's sibling-directory lookup returned
empty paths in the temporary checkout, so GHC looked under `/src` and reported
GHC-49196. All four missing source paths exist in the pinned package trees
above. Neither failure was rerun. The package-database script was checked with
a command stub for both selections, including paths with spaces and missing
inputs. Its test commands have not been run at this checkpoint.

**Previous checkpoint.** The following whole-suite and allocation results
apply to the earlier compiler.

The unfrozen two-stage build of `06f1bc6830` completed in 9m35s on six cores. All 31 focused GHC tests passed on its dynamically linked Stage 2 compiler. The book passed 43/43, the Showcase matched all 650 lines, and the interface and source-hidden client checks passed. The native driver covered 38 cases. Real downstream clients exercised the vector transport in both directions, the library’s Leibniz equality conversion, and the successor law at two erased indices. The successor clients returned `(17,23,42,True,True)` at both optimization levels. Removing the proof, swapping the indices and passing a programmatic fixed argument each failed at compile time.

The complete Linux x86-64 normal-way GHC run took 32m02s. It recorded 11,586 expected passes, 100 expected failures, 20 fragile tests, zero framework failures and zero unexpected performance results. One RTS test, `linker_unload`, timed out during its second unload loop in the 12-worker run. The same registration passed alone in 53.85s with the same compiler, test input and default timeout. The RTS and this test have identical source on the base and candidate branches.

For eleven compiler allocation tests with measurements from the preceding public System DE compiler, changes ranged from −0.049% to +0.097%. The comparison covers those eleven inputs on this host. A like-for-like ordinary performance comparison against `dependent-haskell` at `85da58eb0a` remains open. [Previous compiler and measurements](https://github.com/TharkunAB/dependent-ghc/blob/a2797ed080ad7f4a44eabda043a8538035fbf1f8/HANDOFF.md)

## Where to resume

1. **Rebase onto the current integration branch first.** Fetch the current
   `dependent-haskell` and confirm that the selected integration revision
   contains the incoming interface-format change. Reapply the outstanding
   System DE changes on a fresh integration branch so the published
   `system-de` history stays intact. Before building, use the current interface
   version on that base plus one (86 if 85 is the latest assigned suffix). This checkpoint already uses 85 for ordinary
   `.hi` files. Check [hiVersion](compiler/GHC/Settings/Constants.hs) and
   the separate [HIE version and header variants](compiler/GHC/Iface/Ext/Types.hs)
   against the actual base. Keep distinct wire formats distinguishable.
   Rebuild the compiler and libraries together, then qualify the rebased
   compiler with the explicit package roots above.
2. **Check a named logical result across an interface.** A verified immediate lambda can supply a finite argument today. An ordinary imported `f :: A %L -> R` promises a finite input and can return bottom. Start with one saturated, explicitly published, nonrecursive constructor function. An O0 provider exporting `copy(..)` can supply a typed body with `readOpenDefinition`. Recheck its actual binders and fields, record the body dependency, and account for local and imported rewrite rules before using that result. Check that editing only the body recompiles an importing client. Preserve ordinary demand at both optimization levels. [Source evaluator](compiler/GHC/Tc/Gen/ClosedEval.hs) · [Core finite-argument checker](compiler/GHC/Core/Termination.hs)
3. **Generalize induction and proof composition.** The native producer checks Nat and list proofs and boxed theorems over branching algebraic datatypes. A constructor step can use a separate hypothesis for each recursive child and checked earlier theorems at finite operands. The tree example uses a closed index kind. Open payload kinds and genuinely dependent motives still need typing and reduction rules. For the library spelling `cong Succ (proof k)`, establish the imported combinator’s proof evidence. Its current interface withholds the body. `Data.Type.Equality.apply Refl` is a smaller next case with a visible implementation. [Source proof checker](compiler/GHC/Driver/NativeNatTransport/Proof.hs) · [Native premise checker](compiler/GHC/Driver/NativeNatTransport.hs)
4. **Complete the modal typing and equality rules.** Logical universes, general abstraction judgments and mode-preserving substitution remain open. Equality reflection must type the witness in the outer context. Congruence introduces a separate inner context. Irrelevant application also requires established irrelevance of the argument slot and agreement of the instantiated result types. Primitive coercion arguments cover selected cases. Runtime erasure of a Haskell argument alone cannot justify identifying two distinct indices. [Rule-by-rule comparison](docs/dependent-haskell/SYSTEM-DE-MODALITY.md)
5. **Broaden source and backend support.** The opt-in producer accepts a single checked transport or boxed theorem and its retained proof. The branching path can use local checked auxiliary theorems. Existing transport examples can also include one independent nonrecursive ordinary helper. It relies on GHC’s native object backend. Default `-fno-code` supports ordinary importers through an in-memory interface. Check-only interface writes, explicit bytecode production, HIE, profiling and arbitrary mixed declaration groups need separate designs. Keep testing freshness, failure without replacing an old pair, and source-hidden imports. [Native driver suite](testsuite/tests/ghc-api/nat_induction/NatNativeDriver.sh)
6. **Establish the correspondence with lazy execution.** The standalone Lean model proves substitution and a common finite result for Nat motives that satisfy its zero and successor premises, under any valuation of the fixed parameters. The bridge from GHC’s coercion checks to those premises remains to be proved. Run `lean -DwarningAsError=true` on the linked file with Lean 4.36.0. The separate research model also covers shared reads of finite heap values. General GHC Core and STG can also observe divergence, exceptions, `seq` and sharing. Connect checked source and Core evidence to those semantics before extending automatic erasure. [Runnable motive proof](docs/dependent-haskell/examples/native-nat-transport/FixedParameters.lean) · [Logical data and erasure](docs/dependent-haskell/SYSTEM-DE-MODALITY.md#logical-data-in-a-lazy-implementation)
7. **Close the four logical-soundness gaps.** Type safety and erasure simulation do not prove logical consistency (`Void` uninhabited in `%L`). Keep all four requirements in scope together: (a) termination modality and mode separation (ban general recursion, partial matches, exceptions, `IO`, and `unsafeCoerce` in `%L`, and stop `%P` terms from entering logical positions including erased arguments and equality witnesses); (b) strict positivity and guarded recursive `newtype` checks for logical datatypes; (c) universe stratification for logical sorts, because `Type :: Type` admits Hurkens' paradox even without general recursion and with strict positivity; and (d) a normalization proof (such as Normalization by Evaluation) for the logical fragment so consistency follows from progress and canonical forms, within Gödel's second incompleteness bound on metatheory universe strength. [Logical soundness obligations](docs/dependent-haskell/specs/logical-equality.rst)
8. **Design module-local default extensions (`-XLogical` and `-XLogicalData`).** Once the core logical-mode extension matures, add module-local default extensions mirroring `-XStrict` and `-XStrictData` (`-XLogical` implying `-XLogicalData`, both gated on or implying the logical-mode extension). `-XLogicalData` defaults declared `data` and `newtype` definitions to the logical fragment with an explicit `%P` opt-out; `-XLogical` defaults written `->`, `foreach`, and `forall` binders to `%L` with explicit `%P` as the escape hatch. Keep the changed default strictly module-local so imported programmatic signatures stay `%P`, specify unannotated locals, instances, `deriving`, and Template Haskell behavior, and keep `%L` distinct from strict evaluation. [Module-local default extensions](docs/dependent-haskell/specs/logical-equality.rst)

## Merge assessment

The results above apply to the candidate based on `85da58eb0a`. Review the rebased candidate against the new integration revision. Review the modal Core representation, interface reader and writer, recompilation, and Core Lint as one change. Review the source rules and the opt-in native producer as separate concerns. Any intermediate commit selected for landing needs its own buildable tests.

The native producer is off by default. The branch also changes shared Core, typechecking, the interface format and the boot libraries. Changing the interface version requires rebuilding dependent packages. Before promoting a release compiler, run a clean bootstrap or bindist install, rebuild downstream packages with it, and compare ordinary compile cost with an identified current-base compiler. The measurements above use an earlier System DE compiler. Keep the native path experimental through integration. Completion of the full logical calculus is a separate milestone.

The broader fork roadmap has 56 cards. The table counts 25 completed upstream, 26 implemented on the fork, and five partial. The five are **Dependent Haskell**, **Dependent Core language**, **Clean up the language**, **Syntactic unification**, and **Visible forall**. Those counts describe the roadmap’s examples. Full System DE and upstream acceptance have separate criteria. [Roadmap and evidence per card](docs/dependent-haskell/ROADMAP.md)
