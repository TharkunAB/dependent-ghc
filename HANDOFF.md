# System DE compiler handoff

The `system-de` branch adds a checked fragment of Liu and Weirich's System DE to GHC. The termination mode on a binder describes the argument a caller may supply. The body and its result retain their own typing judgment. In particular, a function with a logical parameter can still diverge. [Design, typing rules and implementation order](docs/dependent-haskell/SYSTEM-DE-MODALITY.md)

## Get the compiler

Start from the public branch. Its history includes the base compiler at `72a72fbbf7` through merge `ca43ec5038`. Use the libraries built in this checkout. The modal compiler writes interface suffix 85. The base compiler uses suffix 84. The Linux build used GHC 9.14.1, Alex 3.5.4.0, Happy 2.1.7, Autoconf, Automake and GCC. Make these tools available on `PATH` before running `./boot`.

```sh
git clone --branch system-de --single-branch https://github.com/TharkunAB/dependent-ghc.git
cd dependent-ghc
git config submodule.libraries/binary.url https://github.com/haskell/binary.git
git submodule update --init --recursive
./boot
./configure GHC=ghc-9.14.1
hadrian/build -j3 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' \
  stage1:exe:ghc-bin stage1:lib:ghc stage2:exe:ghc-bin stage2:exe:ghc-pkg
ghc="$PWD/_build/stage1/bin/ghc"
"$ghc" --info
```

The URL override lets Git fetch the pinned `binary` revision `4cc3fe29c8`. The GitLab remote in `.gitmodules` reports `not our ref` for that commit. With the override, an independent shallow clone checked out all 34 recursive gitlinks at their recorded revisions.

The driver in `_build/stage1/bin` is the Stage 2 compiler. Compare the project Git commit in its `--info` output with `git rev-parse HEAD`. A documentation-only commit can follow the tested compiler revision. [Hadrian build instructions](hadrian/README.md)

## Source example

```haskell
{-# LANGUAGE DependentTypes #-}
module Colours where

import GHC.TerminationMode (L)

data Colour = Red | Green | Blue

isRed :: Colour %L -> Bool
isRed c = case c of
  Red -> True
  _   -> False

paint :: Bool %L -> Colour
paint b = if b then Green else Red
```

A client can call `isRed Red`. A client defining `f :: Colour -> Bool` cannot pass its ordinary parameter in `f x = isRed x`. GHC checks this when it compiles the client, using the provider's interface. [Maintained source and rejection tests](testsuite/tests/dependent/should_run/LogicalEnumerationArguments.sh)

## Verified revision

The two-stage build of merge `ca43ec5038` took 46m13s on three cores. All 30 selected registered tests passed. The selection covered the modal compiler, the features brought in from the base branch, and exact printing of promoted unboxed sums. Fifteen additional finite-value and Core lint checks passed. A separately compiled client exercised the negative-literal and logical-arrow interface keys together at `-O0` and `-O2`. The downstream book passed all 43 checks on this same compiler.

The Stage 2 compiler at `f043a36545` also accepts an ordinary enumeration result, as in `paint` above. All seven selected registered tests passed on this revision. A separate client compiled and ran at both `-O0` and `-O2` with its provider source hidden. The client also exercised the diagnostic for a computed logical operand.

## Published compiler and open checks

The branch includes compiler revision `0272657781f984bb90a88becc228eb45e87de903`. It checks finite constructor trees and conditionals at logical value arguments. It adds a retained index such as `orderIndex :: foreach (order %L :: Ordering) -> Proxy order` and direct same-module calls such as `checked @'Red` for `checked :: forall (c %L :: Colour). Proxy c`. Explicit instantiation of an imported erased logical function still gives GHC-43987.

The native Stage 2 build and all 11 selected source and API tests passed. The source-hidden client and explicit erased-binder checks passed at `-O0` and `-O2`. Programming Language Foundations in Haskell passed all 43 compiler checks with its library revision `3b3d6e63e9`. The new retained-index example printed `(GT,Proxy)`.

### Retained induction on naturals

Compiler `fa7e9dae2c` handles a natural bound by `foreach (n %L :: Nat)`.
A constructor match on that argument makes its predecessor available as a
logical argument in the successor branch. The current Showcase proves
right identity for the ordinary addition function from the library:

```haskell
plusZeroLogical :: foreach (n %L :: DepBase.Nat) -> DepBase.plus n 0 :~: n
plusZeroLogical DepBase.Zero = Refl
plusZeroLogical (DepBase.Succ k) = case plusZeroLogical k of Refl -> Refl
```

A client with only its provider's interface and object ran the proof at
`-O0` and `-O2` with Core and STG lint. The same recursive call on a
predecessor from a programmatic argument gives GHC-89317. An irrefutable
pattern and a shadowed predecessor also fail the source checks. This proof
inspects a runtime natural. Equality reflection for induction at an erased
index remains open. [Runnable example](docs/dependent-haskell/Showcase.hs) · [Compiler checks](testsuite/tests/dependent/should_run/LogicalRetainedEnum.sh)

### Where to resume

The Showcase driver passed all 644 expected output lines, generated interface checks, and source-hidden client checks on `fa7e9dae2c`. Its family-prefix example reads unannotated `ForallVisT` and `ArrowT` as matchable in a reified kind. Template Haskell reports consumed family parameters as explicitly unmatchable. Both the earlier compiler at `ca43ec5038` and this compiler returned these shapes.

Showcase needs the library revision that exports `minSize` and `Data.Char.Dependent`. Set `DEPENDENT_BASE_DIR` to the `dependent-base` subdirectory of that checkout. Then run the driver from the compiler checkout. [Compatible library revision](https://github.com/TharkunAB/dependent-libraries/tree/e75265894f5ad2f65646b7d2ac77fb0031dcdc64)

```sh
bash docs/dependent-haskell/check-showcase.sh "$ghc" "$("$ghc" --print-libdir)"
```

The earlier `0272657781` compiler completed the ordinary suite with 11,553 expected passes, 100 expected failures, and 18 unexpected diagnostic, output, or build-location differences. A replay with a separate temporary directory resolved the build-location difference. Ordinary-suite qualification of the retained-induction revision and checked equality reflection remains open.

## Run the compiler checks

From the configured checkout, use the Stage 2 driver built above:

```sh
hadrian/build -j3 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' test \
  --test-compiler="$ghc" --test-have-intree-files --test-way=normal \
  --test-root-dirs=testsuite/tests/dependent/should_run \
  --only='SystemDELogicalBool LogicalEnumerationArguments SystemDELogicalTidyResult SystemDELogicalTidyResultO2 SystemDEModifierProvenance SystemDEProgrammatic LogicalRetainedEnum SystemDEErasedLogical'
hadrian/build -j3 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' test \
  --test-compiler="$ghc" --test-have-intree-files --test-way=normal \
  --test-root-dirs=testsuite/tests/ghc-api \
  --only='FiniteLogicalArgument LogicalArrowRoundTrip RetainedBinderMode ForAllBinderMode ErasedLogicalTypeApp NativeDependentCore'
```

## Next steps

The full calculus still requires a general logical typing judgment, induction on logical data, equality reflection and a proof-erasure argument for lazy Haskell. A first reflection check can reuse nominal FC evidence for a literal `Refl` at convertible endpoints. A proof such as right identity for addition at an open natural index needs a checked induction step. A termination annotation alone cannot supply that evidence.

Before merging into the base compiler, run the full ordinary GHC testsuite, the dependent tests, and the downstream source suites on the same revision. Measure the cost on ordinary Haskell. Reconcile any subsequent base commits by fast-forwarding the public branch through a merge.
