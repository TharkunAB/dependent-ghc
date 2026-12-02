# Exploratory Spike: `typeEvalPlugin` and OTT / XTT as GHC Plugins

Status: Exploratory draft spike (companion to PR #13; keeps OTT and XTT out of GHC Core)

## 1. Purpose

GHC's existing plugin API provides `tcPlugin` (for constraint solving and
type-family rewriting via `tcPluginRewrite`) and `installCoreToDos` (for Core
verification and transformation). However, open type-level evaluation in
`GHC.Tc.Gen.OpenTypeEval.observeOpenType` evaluates source-level functions in
types without invoking `tcPluginRewrite`.

As a result, a plugin cannot today supply reduction rules for custom
extensional-equality primitives (such as `ObsEq`, `castObs`, or XTT path
application `at p i0 ~> x` and `coe`) when those primitives appear inside open
type evaluation or dependent type-level `case` expressions.

This spike explores keeping **OTT (Observational Type Theory)** and **XTT
(Cubical Type Theory with UIP)** completely **out of GHC Core** by adding a
single general **`typeEvalPlugin`** hook to `GHC.Driver.Plugins` and invoking
it as a fallback inside `GHC.Tc.Gen.OpenTypeEval.observeOpenType`.

## 2. Three-Hook Plugin Architecture (OTT and XTT)

An OTT or XTT library-plus-plugin combines three GHC plugin hooks:

1. **`typeEvalPlugin` (`GHC.Tc.Gen.OpenTypeEval`)**:
   - Invoked only when native `observeOpenType` gets stuck (returns `Left`) on
     an application `f arg_1 ... arg_n :: result_kind`.
   - For **OTT**: reduces type-directed `ObsEq` on structured types and reduces
     `castObs` when the type indices match a known structural rule.
   - For **XTT**: reduces endpoint applications `at (p :: Path a x y) i0 ~> x`,
     `at (p :: Path a x y) i1 ~> y`, and `coe` along constant or structured
     interval lines inside open type evaluation and type-level `case`.
   - Validates `typeKind result_ty `tcEqType` result_kind` before accepting the
     plugin result. Has zero cost when no plugin overrides `typeEvalPlugin`.

2. **`tcPlugin` (`GHC.Tc.Solver`)**:
   - Discharges equality and path constraints (`ObsEq`, `Path`, `PathP`) using
     `UnivCo (PluginProv "...")` evidence, checks endpoint agreement at `i0`
     and `i1`, and applies congruence and function extensionality rules.

3. **`installCoreToDos` (`GHC.Core.Opt.Pipeline`)**:
   - Verifies plugin-specific invariants over the resulting Core program before
     code generation:
     - Checks that interval values (`I`) are never scrutinized by `case` or
       `seq`.
     - Checks totality verdicts (`TotalityFun VerdictTotal` in `totalityInfo`)
       on every function passed to `substObs` or `funExt`.
     - Erases or rewrites certified identity casts cleanly when UIP holds.

## 3. Soundness Under `seq` and Bottom: The POPL 2006 Moral Contract

Haskell includes non-termination (`⊥`) and `seq :: a -> b -> b`. Unrestricted
function extensionality is unsound in partial Haskell because:

```haskell
f, g :: () -> ()
f = undefined
g = \_ -> undefined
```

agree on every argument (`f x = ⊥ = g x`), yet `seq f ()` diverges while
`seq g ()` evaluates to `()`.

Rather than changing GHC Core's evaluation semantics, the plugin architecture
follows the **moral correctness contract** of Danielsson, Hughes, Jansson, and
Gibbons (*"Fast and Loose Reasoning is Morally Correct"*, POPL 2006), enforced
mechanically through GHC's existing totality metadata:

1. **Totality gating via `VerdictTotal`**:
   - GHC's totality checker (`GHC.Tc.Gen.Totality.checkModuleTotality`) already
     attaches `TotalityFun VerdictTotal` to certified total definitions (and
     refuses `TotalityUnchecked`, `VerdictNotTotal`, and unverified
     `VerdictTotalAssuming` bindings).
   - The plugin's `installCoreToDos` verifier rejects any call to `funExt` or
     `substObs` whose function arguments do not carry `TotalityFun VerdictTotal`.
   - Both `f = undefined` and `g = \_ -> undefined` fail totality and are
     rejected before extensionality can equate them.

2. **`seq`-freedom on extensional values**:
   - Even for total functions, `seq` on a function-typed value or interval
     variable can observe WHNF structure.
   - The `installCoreToDos` pass rejects `case` / `seq` scrutiny on interval
     variables (`I`) and rejects strict evaluation of function values inside
     extensionality-checked scopes.
   - Under totality + `seq`-freedom, the total fragment obeys the POPL 2006
     correspondence: equational proofs derived in the total extensional model
     remain sound for total Haskell programs.

## 4. What Works via Plugin vs. What Still Requires GHC Core Changes

| Capability | Plugin (`typeEvalPlugin` + `tcPlugin` + `installCoreToDos`) | Requires GHC Core changes |
| :--- | :--- | :--- |
| Proof evidence | Emits `UnivCo (PluginProv ...)` in `tcPlugin`; zero changes to `GHC.Core.Coercion` | Kernel-verified proof terms without trusting `PluginProv` |
| Interval `I` (`i0`, `i1`) | Abstract library type + `installCoreToDos` pass enforcing no `case`/`seq` on `I` | Native unlifted `Interval# :: TYPE ZeroBitRep` enforced by `GHC.Core.Lint` (see PR #13) |
| Function extensionality | Works with `foreach` + `%U` lambdas: `funExt p = mkPath (\i x -> at (p x) i)` | Definitional eta/interval substitution in `GHC.Core.TyCo.Compare` |
| Endpoint reduction in types | `typeEvalPlugin` reduces `at p i0 ~> x` and `at p i1 ~> y` in `OpenTypeEval` and type-level `case` | Native reduction rules in `GHC.Core.FamInstEnv` / `OpenWhnf` |
| Proof irrelevance (UIP) | Enforced by plugin solver + zero-bit `Proxy#` / `UnivCo` erasure | Kernel-verified `SProp` sort with definitional proof irrelevance |
| Totality and `seq` gating | `installCoreToDos` checks `TotalityFun VerdictTotal` and forbids `seq` on `I` and extensional functions | Type-system-level `seq`-free kind or modality |

## 5. Compiler Touchpoints in This Spike

1. `compiler/GHC/Driver/Plugins.hs` (re-exported by `GHC.Plugins`):
   - Adds `TypeEvalPlugin`, `TypeEvalPluginHook`, `defaultTypeEvalPlugin`, and
     the `typeEvalPlugin` field on `Plugin` (defaulting to
     `defaultTypeEvalPlugin` in `defaultPlugin`).
   - Updates `isHoleFitOnlyPlugin` so a plugin overriding `typeEvalPlugin` is
     not misclassified as hole-fit-only.
   - Documents the hook in `Note [Plugin hooks and Dependent Haskell pipelines]`.
2. `compiler/GHC/Tc/Gen/OpenTypeEval.hs`:
   - Adds `tryTypeEvalPlugins` as a stuck-call fallback in `observeOpenType`.
   - Fast-paths to `Nothing` with zero work when no plugin overrides
     `typeEvalPlugin`.
   - Checks `typeKind res `tcEqType` result_kind` before accepting any plugin
     result.
3. `testsuite/tests/dependent/should_compile/TypeEvalPluginSpike.hs`:
   - Minimal stub illustrating a `Plugin` overriding `typeEvalPlugin` with
     `defaultPlugin { typeEvalPlugin = ... }` and the target XTT/OTT interface.

## 6. Honest Status

Implemented and typechecked in this spike:

- This design specification.
- The `TypeEvalPlugin` / `typeEvalPlugin` API in `GHC.Driver.Plugins`
  (re-exported by `GHC.Plugins`).
- The stuck-call fallback hook `tryTypeEvalPlugins` in
  `GHC.Tc.Gen.OpenTypeEval.observeOpenType` with kind-agreement validation and
  a zero-overhead empty-plugin fast path.
- A minimal stub example under `testsuite/tests/dependent/should_compile/`.

Not yet implemented (follow-up work):

- A full external OTT or XTT plugin package implementing `typeEvalPlugin`,
  `tcPlugin`, and `installCoreToDos` (`VerdictTotal` + `no-case/seq-on-I`).
- Passing `TcGblEnv` / local `Given` equalities or dependency-tracking
  (`[(Name, Maybe Name)]`) from `typeEvalPlugin` back into `observeOpenType`
  for incremental recompilation tracking.
- Full Hadrian rebuild and end-to-end plugin testsuite run.
