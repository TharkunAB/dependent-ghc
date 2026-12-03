# System DE compiler handoff

The `system-de` branch adds a checked fragment of Liu and Weirich's System DE to GHC. The termination mode on a binder describes the argument a caller may supply. The body and its result retain their own typing judgment. In particular, a function with a logical parameter can still diverge. [Design, typing rules and implementation order](docs/dependent-haskell/SYSTEM-DE-MODALITY.md)

## Get the compiler

Start from the public branch. The System DE merge `cb9ab6b206` includes the base compiler at `85da58eb0a`. Use the libraries built in this checkout. The modal compiler writes interface suffix 85. The base compiler uses suffix 84. The Linux build used GHC 9.14.1, Alex 3.5.4.0, Happy 2.1.7, Autoconf, Automake and GCC. Make these tools available on `PATH` before running `./boot`.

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

## Checked logical arguments and equality reflection

Compiler `b3d990ae56` checks constructor trees, conditionals and exhaustive constructor matches at logical value arguments. An ordinary logical arrow can return a closed structural type with lazy fields. Its result has the usual Haskell evaluation behavior. An explicit type application can supply a finite constructor tree to an erased logical binder in another module.

```haskell
checkedNat :: forall (n %L :: Nat). Proxy n
checkedNat = Proxy

successor :: forall (n %L :: Nat). Proxy ('Succ n)
successor = checkedNat @('Succ n)
```

The compiler checks the successor's field using the lexical mode of `n`. The same call with an ordinary type variable gives GHC-43987. The interface preserves this distinction when the client's source path excludes the provider. [Separate provider and client](testsuite/tests/dependent/should_run/SystemDEErasedLogical.sh)

Inside a GADT match, `reflectEq` can reuse the branch's nominal evidence. The checked witness can use `Refl`, `Data.Type.Equality.sym` and `trans`. The caller still evaluates the outer boxed proof when the source matches it.

```haskell
reflectLength :: forall a n. (Add n 'Z :~: n) -> Vec a n -> Vec a (Add n 'Z)
reflectLength proof values = case proof of
    Refl -> reflectEq (Refl :: Add n 'Z :~: n) values
```

The witness checks in the context that precedes the call. A boxed proof variable by itself cannot justify erasure. [Runtime demand and rejection tests](testsuite/tests/dependent/should_run/SystemDECheckedReflectEq.sh)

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
inspects a runtime natural. A later compiler supports the erased-index transport described below. [Runnable example](docs/dependent-haskell/Showcase.hs) · [Compiler checks](testsuite/tests/dependent/should_run/LogicalRetainedEnum.sh)

### Closed logical inputs and ordinary arguments

Compiler `9925c54916` accepts a constructor of a closed parameterized type
at a logical argument. A non-recursive let can supply a checked field.
An ordinary argument can also precede an explicit erased logical index.
These two calls appear in the runnable Showcase.

```haskell
optionalFlag :: Maybe Bool %L -> Bool
optionalFlag Nothing = False
optionalFlag (Just value) = value

logicalIndexAfterFlag :: Bool -> forall (n %L :: Nat). Proxy n
logicalIndexAfterFlag _ = Proxy

-- These expressions evaluate to True and Proxy, respectively.
optionalExample = optionalFlag (let enabled = True in Just enabled)
indexExample = logicalIndexAfterFlag (error "unused flag") @('S 'Z)
```

The client must supply the erased index explicitly. The ordinary argument
keeps its usual demand behavior. A programmatic type variable still fails
the logical operand check when the client imports the provider.
[Source and interface tests](testsuite/tests/dependent/should_run/SystemDEErasedLogical.sh)

The complete normal-way GHC testsuite passed on this compiler with test
revision `9d96f52d64`. It recorded 11,574 expected passes, 100 expected
failures, zero unexpected results, and zero framework failures. The harness
tracked 20 fragile tests. All 43 downstream book checks passed. The Showcase
at `3d2b7f1082` matched all 648 expected output lines.

### Checked function application and longer argument lists

Compiler `94420a0f9b` checks `Data.Type.Equality.apply` in a reflection
witness. A proof relating two matchable type functions and a proof relating
their arguments supply nominal evidence for the two applications. The two
ordinary case expressions in this example still evaluate their boxed proofs.

```haskell
liftApplication :: forall f g a b. (f :~: g) -> (a :~: b) -> f a -> g b
liftApplication fg ab xs = case fg of
  Refl -> case ab of
    Refl -> reflectEq
      (apply (Refl :: f :~: g) (Refl :: a :~: b)) xs
```

A complete function signature can also put a specified logical `forall`
after several plain monomorphic arguments. A strict logical value parameter
still has the ordinary demand of its bang pattern. The unfrozen build took
58m32s. All eleven selected modal tests passed, including separate clients at
`-O0` and `-O2`. Both GHC API application tests, the interface binder test,
the diagnostic checks and the seven snapshot checks passed. Programming
Language Foundations in Haskell passed all 43 checks. The expanded Showcase
matched all 648 expected lines on this compiler.
[Application and demand checks](testsuite/tests/dependent/should_run/SystemDECheckedReflectEq.sh)

The full normal-way suite on this build recorded 11,570 expected passes,
100 expected failures, zero unexpected functional or framework results, and
20 fragile tests. Eleven compiler allocation measurements fell below their
expected ranges. The decreases ranged from 1.1% to 66.4% against the previous
modal baseline. The largest was `QuickLookOrdinaryChain`, from 148,278,352
to 49,790,896 bytes. The performance expectation in this commit covers only
allocation decreases for those eleven tests in the normal way.

### Transport at an erased natural index

A source module can declare the usual induction proof on a retained natural,
then use the proof at an erased index:

```haskell
plusZeroLogical :: foreach (n %L :: DepBase.Nat) -> DepBase.plus n 0 :~: n
plusZeroLogical DepBase.Zero = Refl
plusZeroLogical (DepBase.Succ k) =
  case plusZeroLogical k of Refl -> Refl

transport :: forall (n %L :: DepBase.Nat) a.
             Vec a (DepBase.plus n 0) -> Vec a n
transport xs = reflectEq (plusZeroLogical n) xs
```

At compiler revision `5e7746a7d4`, build this provider with the standalone
`NatTransportFromSource --definition` tool. Its source checker checks both
proof equations, the identity of the predecessor and the use of the payload.
The native checker verifies the family reductions at zero and successor.
It emits an ordinary opaque interface and an object that returns the original
vector. An ordinary GHC client can import `transport` using those files.
The index and recursive proof have no runtime representation in the provider.
The public example includes a complete producer, an importing client and
the build commands. [Runnable example](docs/dependent-haskell/examples/native-nat-transport/README.md)

Separate clients exercised both directions of the real library equality at
`-O0` and `-O2`. Each client returned the expected head and observed the
expected exceptions for the payload and tail. A same-byte edit left the
producer fresh. Replacing the proof's zero branch with a same-typed bottom
made the producer stale and it refused to regenerate the pair.

The same compiler supports logical cases on computed finite values, lexical
proof bindings, and retained and erased logical arguments at closed types
such as `Maybe Bool`. The expanded Showcase matched 650 expected output
lines and passed its interface and source-hidden client checks. The downstream
book passed all 43 checks. All 28 selected GHC tests passed on this compiler,
including a repeat of the interface test after fixing its temporary
package directory quoting.

The full normal-way suite on this compiler recorded 11,573 expected passes,
100 expected failures and 20 fragile tests. There were zero unexpected
functional results and zero framework failures. The testsuite flagged eleven
allocation decreases against the older baseline. All eleven passed a separate
run against the measurements for the preceding published compiler. The
largest absolute change in those eleven whole-suite measurements relative
to the preceding compiler was 0.059%.

### Earlier verification and downstream setup

The unfrozen two-stage build of `b3d990ae56` took 23m35s on three cores. All 15 selected modal and GHC API tests passed. The HIE test, diagnostic inventory, both export snapshots, parser dependency count and temporary-directory regression also passed. Programming Language Foundations in Haskell passed all 43 checks with library revision `3b3d6e63e9`. The Showcase examples at `b1cbf662b0` matched all 646 expected output lines and passed the remaining HIE and source-hidden client checks on that compiler.

Showcase needs the library revision that exports `minSize` and `Data.Char.Dependent`. Set `DEPENDENT_BASE_DIR` to the `dependent-base` subdirectory of that checkout. Then run the driver from the compiler checkout. [Compatible library revision](https://github.com/TharkunAB/dependent-libraries/tree/e75265894f5ad2f65646b7d2ac77fb0031dcdc64)

```sh
bash docs/dependent-haskell/check-showcase.sh "$ghc" "$("$ghc" --print-libdir)"
```

The complete normal-way GHC testsuite passed on `b3d990ae56` using the test files at `c950192450`. It recorded 11,574 expected passes, 100 expected failures, and zero unexpected or framework failures. The harness tracked 20 fragile tests separately. These revisions have identical compiler and library sources. The whole-suite run used a separate temporary directory and the in-tree Stage 2 tools.

## Run the compiler checks

From the configured checkout, use the Stage 2 driver built above:

```sh
hadrian/build -j3 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' test \
  --test-compiler="$ghc" --test-have-intree-files --test-way=normal \
  --test-root-dirs=testsuite/tests/dependent/should_run \
  --only='SystemDELogicalBool LogicalEnumerationArguments SystemDELogicalTidyResult SystemDELogicalTidyResultO2 SystemDEModifierProvenance SystemDEProgrammatic LogicalRetainedEnum SystemDEErasedLogical SystemDECheckedReflectEq SystemDELogicalStructuralCase SystemDEStrictLogical'
hadrian/build -j3 --flavour=quick --docs=none 'stage1.ghc.ghc.hs.opts += -O1' test \
  --test-compiler="$ghc" --test-have-intree-files --test-way=normal \
  --test-root-dirs=testsuite/tests/ghc-api \
  --only='FiniteLogicalArgument LogicalArrowRoundTrip RetainedBinderMode ForAllBinderMode ErasedLogicalTypeApp NativeDependentCore NatInductionCertificate'
```

## Next steps

The standalone producer supports one checked unary induction with a neutral erased index. Ordinary GHC source compilation of the provider, motives over other datatypes, and an induction hypothesis in a general logical context remain open at this revision. The paper's logical typing judgment and the erasure argument for lazy Haskell also remain open. [Induction rules and scope](docs/dependent-haskell/SYSTEM-DE-MODALITY.md)

Before merging into the base compiler, run the full ordinary GHC testsuite, the dependent tests, and the downstream source suites on the same revision. Measure the cost on ordinary Haskell. Reconcile any subsequent base commits by fast-forwarding the public branch through a merge.
