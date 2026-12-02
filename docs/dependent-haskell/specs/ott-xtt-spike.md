# Exploratory Spike: Observational Equality (OTT) and XTT in GHC Core

Status: Exploratory spike (draft, opt-in behind `-XObservationalTypes`)

## 1. Purpose

GHC Core represents propositional equality with homogeneous primitive coercions
`(~#) :: forall k. k -> k -> CONSTRAINT ZeroBitRep` (`eqPrimTyCon`). This
equality is intensional: two functions `f, g :: a -> b` that agree on every
input are not provably equal in Core without an axiom.

This spike compares two UIP-preserving extensions to GHC Core that add
function extensionality and congruence while keeping coercion erasure intact:

1. **OTT-Core (Observational Type Theory)**: a type-directed observational
   equality `ObsEq#` with totality-gated `castObs` and structural reduction on
   types.
2. **XTT (Cubical Type Theory with UIP)**: an unlifted, zero-bit interval
   `Interval#` with endpoints `I0#` and `I1#`, heterogeneous path types
   `PathP#`, and a UIP-preserving coercion operator `coe`.

Both designs avoid full univalence (`ua`) and higher inductive types so that
equality proofs remain zero-bit and erase cleanly before STG.

## 2. OTT-Core vs. XTT in GHC Core

| Aspect | OTT-Core (`ObsEq#` + `castObs`) | XTT (`Interval#` + `PathP#` + `coe`) |
| :--- | :--- | :--- |
| Primitive types | `ObsEq# :: forall k. k -> k -> CONSTRAINT ZeroBitRep` | `Interval# :: TYPE ZeroBitRep`, `I0#`, `I1# :: Interval#`, `PathP# :: forall k. (Interval# -> k) -> k -> k -> CONSTRAINT ZeroBitRep` |
| Function extensionality | Type-directed rule: `ObsEq# f g` reduces to `forall x y. ObsEq# x y -> ObsEq# (f x) (g y)` | Direct lambda swap: `funExt p = \i x -> p x i` |
| Congruence (`cong`) | Derived from structural rules on each type constructor | Direct composition: `cong f p = \i -> f (p i)` |
| Transport / coercion | `castObs` computes by induction on the two type indices; blocks on neutral types | `coe` computes by induction on the interval-indexed type line `A :: Interval# -> Type`; UIP keeps `coe` boundary-regular (`coe r r A x = x`) |
| `GHC.Core.Type` impact | Small: `ObsEq#` sits in `TyConApp`; needs no new `Type` constructor | Medium: interval variables need either a new binder form or unlifted `TyVar` binders of kind `Interval#` with endpoint substitution `[I0#/i]`, `[I1#/i]` |
| `GHC.Tc.Solver` impact | Adds type-directed decomposition rules for `ObsEq#` on arrows, `DepFunTy`, products, and algebraic types | Adds boundary-checking constraints (`p I0# ~ x`, `p I1# ~ y`) and interval substitution in `GHC.Tc.Solver.Equality` |
| `GHC.Core.Lint` impact | Checks `ObsEq#` kind homogeneity and totality prerequisites on `castObs` | Checks that `Interval#` has no runtime case elimination and that every `PathP#` abstraction matches its declared endpoints at `I0#` and `I1#` |
| Proof erasure (`CoreToStg`) | Zero-bit (`CONSTRAINT ZeroBitRep`), erases like `(~#)` | Zero-bit (`CONSTRAINT ZeroBitRep` and `TYPE ZeroBitRep`), erases when `coe` reduces or compiles to identity under UIP |

## 3. Soundness Boundary: `seq` and Bottom (`⊥`)

Haskell is a partial language with `seq :: a -> b -> b`. In standard Haskell,
function extensionality is **unsound** without restrictions:

```haskell
f, g :: () -> ()
f = undefined
g = \_ -> undefined
```

For every argument `x :: ()`, `f x` and `g x` both diverge, so `f` and `g` are
pointwise equal. However, `seq f ()` diverges while `seq g ()` evaluates to
`()`. An unrestricted extensionality rule that equates `f` and `g` allows
casting a proof of `seq g () ~ ()` into `seq f () ~ ()`, or distinguishing
supposedly equal values at runtime.

Therefore, any sound extensional equality in GHC requires two static guards:

1. **Totality (`GHC.Tc.Gen.Totality`)**: extensionality (`funExt`) and
   observational transport (`castObs` / `coe`) must apply only to functions
   certified `Total` by `checkModuleTotality`. Both `f` and `g` above fail
   totality because `undefined` is non-total.
2. **`seq`-freedom (parametricity of evaluation)**: even among total
   definitions, `seq` on a function value observes evaluation-head structure
   (thunk vs. WHNF lambda). A sound extensional fragment must either forbid
   `seq` / strict pattern matching on function-typed values inside
   extensionality-checked scopes, or restrict `ObsEq#` / `PathP#` elimination
   to total, `seq`-free contexts.

This spike records both requirements explicitly. Neither guard is weakened by
this prototype.

## 4. Why UIP Preserves Zero-Bit Coercion Erasure

GHC's `CoreToStg` pass erases every coercion and every zero-bit proof
(`CONSTRAINT ZeroBitRep`, plus total single-constructor proof cases via
`isErasedTotalProofCase` in `compiler/GHC/CoreToStg.hs`).

- **Univalent Cubical Type Theory** breaks zero-bit erasure: a path between
  `Bool` and `Bool` can be `not` (`ua notEquiv`), so `coe` along an abstract
  path must execute non-trivial runtime code (the equivalence function) and
  cannot erase to a zero-bit cast.
- **OTT and XTT enforce UIP** (uniqueness of identity proofs: all equality
  proofs between the same endpoints are equal, and there is no univalence
  axiom). A coercion between equal types changes no runtime representation
  outside explicit structural reductions, and `PathP#` / `ObsEq#` proofs carry
  zero runtime bits (`CONSTRAINT ZeroBitRep`), matching GHC's existing `(~#)`
  erasure model.

Because `Interval#` has kind `TYPE ZeroBitRep` and forbids runtime pattern
matching (`case` on an interval variable is illegal), interval abstractions
also carry zero runtime bits when erased to Core coercions or identity
wrappers.

## 5. Concrete Compiler Touchpoints

1. **Extension flag**:
   - `libraries/ghc-internal/src/GHC/Internal/LanguageExtensions.hs`: add
     `ObservationalTypes` (off by default, no effect on ordinary Haskell or
     `-XDependentTypes`).
   - `compiler/GHC/Driver/Flags.hs`: expose `-XObservationalTypes` and imply
     `-XDependentTypes`.
   - `testsuite/tests/driver/T4437.hs`: register `"ObservationalTypes"` in
     `expectedGhcOnlyExtensions`.
2. **Wired-in zero-bit primitives**:
   - `compiler/GHC/Builtin/KnownKeys.hs`: reserve five unique keys
     (`intervalPrimTyConKey`, `intervalZeroTyConKey`, `intervalOneTyConKey`,
     `pathPrimTyConKey`, `obsEqPrimTyConKey`).
   - `compiler/GHC/Builtin/WiredIn/Prim.hs`: define unexposed zero-bit
     primitive `TyCon`s (`Interval#`, `I0#`, `I1#`, `PathP#`, `ObsEq#`) and
     type builders/predicates (`mkPathPrimTy`, `mkObsEqPrimTy`,
     `isIntervalTy`, `isPathPrimTy`, `isObsEqPrimTy`).
3. **Future solver, lint, and totality phases (not yet implemented)**:
   - `compiler/GHC/Tc/Solver/Equality.hs`: endpoint substitution and boundary
     checking for `PathP#`, and type-directed decomposition for `ObsEq#`.
   - `compiler/GHC/Core/Lint.hs`: reject runtime elimination of `Interval#`
     and verify `PathP#` boundary agreement at `I0#` and `I1#`.
   - `compiler/GHC/Tc/Gen/Totality.hs`: gate `funExt` / `castObs` / `coe` on
     `TotalityStatus == Total` plus static `seq`-freedom checking.
   - `compiler/GHC/CoreToStg.hs`: verify that `Interval#`, `PathP#`, and
     `ObsEq#` erase cleanly as zero-bit values.

## 6. Current Spike Scope

Implemented in this branch:

- This design specification.
- The opt-in `-XObservationalTypes` extension flag wired through
  `GHC.Internal.LanguageExtensions`, `GHC.Driver.Flags`, and `T4437`.
- The unexposed zero-bit wired-in primitive `TyCon`s (`Interval#`, `I0#`,
  `I1#`, `PathP#`, `ObsEq#`) and constructors/predicates in
  `GHC.Builtin.KnownKeys` and `GHC.Builtin.WiredIn.Prim`.
- An exploratory target example (`testsuite/tests/dependent/should_compile/XttIntervalSpike.hs`)
  showing the intended surface programs (`funExt`, `cong`, `ObsIso`).

Not yet implemented (tracked as follow-up work if this spike proceeds):

- Surface syntax and renamer/parser support for interval binders and `PathP`.
- Constraint solver rules for `PathP#` boundary checking and `ObsEq#`
  decomposition.
- `coe` / `castObs` reduction rules and Core Lint checks.
- Static `seq`-freedom checking integrated with `GHC.Tc.Gen.Totality`.
- Full compiler rebuild and testsuite run.
