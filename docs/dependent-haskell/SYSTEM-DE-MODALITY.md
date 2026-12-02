# System DE Termination Modality (`%L` / `%P`) in GHC Core

This document specifies the System DE termination modality for Dependent Haskell in GHC Core, based on Liu and Weirich (ICFP 2023), *Dependently-Typed Programming with Logical Equality Reflection* (`references/system-de.pdf`), and its Coq/Ott mechanization (`references/system-de-coq/coq/lp.ott`, `coq/LTy.v`, `coq/sn_proof.v`, `coq/simulation.v`).

The modality replaces ad-hoc post-hoc totality erasure (`-ferase-total-proofs`) with a Core-Lint-checked type-and-term separation between terminating logical code (`%L`) and general programmatic code (`%P`).

## 1. Motivation and Threat Model

A dependent type system with general recursion is unsound if a non-terminating proof term can be reflected into definitional equality or if a non-terminating type-level computation can instantiate a logical equality proof.

Two concrete failure modes motivate a native modality in Core:

1. **Non-terminating proof reflection.** If a divergent term `loop :: True :~: False` can enter equality reflection, the typechecker derives `Int ~# Bool` and `unsafeCoerce`.
2. **Non-terminating type-level index instantiation (`Bad = Neg Bad`).** Suppose a module defines a closed type family under `-XUndecidableInstances`:
   ```haskell
   data B = T | F
   type family Neg (b :: B) :: B where
     Neg T = F
     Neg F = T
   type family EqB (a :: B) (b :: B) :: B where
     EqB T T = T
     EqB F F = T
     EqB _ _ = F
   type family Bad :: B where
     Bad = Neg Bad
   ```
   Even when two closed lemmas `eqRefl :: forall (b :: B). EqB b b :~: T` and `eqNot :: forall (b :: B). EqB b (Neg b) :~: F` are both proven total by induction on `b`, instantiating both at `Bad` yields `T ~# EqB Bad Bad ~# EqB Bad (Neg Bad) ~# F`. The soundness failure is not in the lemmas; it is in allowing a divergent programmatic type `Bad` to instantiate a logical binder `b`.

System DE solves both failure modes with one mechanism: every binder and function arrow carries a termination mode (`L` or `P`), and Core Lint enforces the fragment boundary.

## 2. Surface Syntax (`%L` and `%P`)

The surface syntax uses GHC's existing modifier mechanism (`HsModifier`), matching `%1` (multiplicity) and `%M` / `%U` (matchability):

- **Function arrows:**
  - `a %L -> b` denotes a function whose argument must belong to the logical fragment `%L`.
  - `a %P -> b` denotes a programmatic function arrow.
  - `a -> b` defaults to `%P`.
- **Retained dependent binders (`foreach`):**
  - `foreach (n %L :: Nat) -> Vec a n`
  - `foreach (n %L :: Nat). Plus n Z :~: n`
  - `foreach {n %L :: Nat}. ...`
  - `foreach (n %P :: Nat) -> ...` (default when omitted)
- **Erased dependent binders (`forall`):**
  - `forall (n %L :: Nat). Vec a (Plus n Z) -> Vec a n`
  - `forall (n %L :: Nat) -> Vec a (Plus n Z) -> Vec a n`
  - `forall {n %L :: Nat}. ...`
  - `forall (a %P :: Type). ...` (default when omitted)
- **Combining modifiers:** `%L` and `%P` combine in any order with `%1` / `%Many` and `%M` / `%U`, for example `a %1 %L -> b`, `a %L %U -> b`, and `foreach (n %1 %L :: Nat) -> ...`.
- **Built-in names:** `GHC.Prim` exports the wired-in kind `TerminationMode` with data constructors `Logical` and `Programmatic` and type synonyms `type L = 'Logical` and `type P = 'Programmatic`. Under `-XDependentTypes`, unqualified `%L` and `%P` modifiers resolve to `'Logical` and `'Programmatic` automatically when not shadowed by a user declaration in scope, matching `%1` under `-XLinearTypes`.
- **Pretty-printing:** Default `%P` annotations are omitted in user and dump output so ordinary Haskell types print byte-identically. `%L` annotations print explicitly on arrows (`%L ->`), `foreach` binders (`foreach (n %L :: T)`), and `forall` binders (`forall (n %L :: T)`).

## 3. Formal Grade Lattice (`coq/lp.ott`)

System DE grades every variable binding with a pair `delta = (rho, theta)`:

- **Relevance (`rho`):** `R` (relevant / `foreach` / runtime `->`) and `I` (irrelevant / erased `forall`), ordered `R <= I`.
- **Termination (`theta`):** `L` (`%L`, logical and strongly normalizing) and `P` (`%P`, programmatic / general-recursive), ordered `L <= P`.

Key operations from `coq/lp.ott`:

- **Context resurrection (`CT_Top`, `lp.ott:744-750`):** Inside type-level and equality-reflection positions, the resurrection operator `rel /\ G` maps `(I, theta)` to `(R, theta)` so erased logical binders `forall (n %L :: N)` become usable as index arguments in `reflectEq`. Resurrection **strictly preserves `theta`**: a `(I, P)` binder becomes `(R, P)` and can never enter an `L` position.
- **Variable rule (`T_Var`, `lp.ott:687-691`):** A variable `x : (rho0, theta0) A` is well-typed at mode `(rho, theta)` only when `rho0 <= rho` and `theta0 <= theta`. Thus an `%L` variable can be used in both `%L` and `%P` positions (`L <= P`), whereas a `%P` variable can never enter an `%L` position.
- **Type-in-type exclusion (`T_TYPE`, `lp.ott:710-712`; `LTy.v:21-38`):** `G |- P TYPE : TYPE` holds only in `P`. `type_in_type_impossible` (`LTy.v:25`) and `ctx_no_tyvar` (`LTy.v:34`) prove that no `L`-mode binder can have kind `Type`: `forall (a %L :: Type)` is ill-formed and rejected in both typechecking and Core Lint.
- **Polymorphic logical Pi types (`T_Pi`, `lp.ott:693-696`; `LTy_PiProg`, `LTy.v:122`):** A logical Pi type may bind a `%P`-mode kind variable `forall (k %P :: Type). ...` whose body is well-formed in `L` as long as `k` appears only in `%P`-mode positions (such as the element kind parameter of `[k]` in `forall (k %P :: Type). foreach (fs %L :: [k]) -> Append fs '[] :~: fs`).
- **Inductive constructors (`T_Zero` / `T_Succ`, `lp.ott:714-723`):** An `%L`-mode constructor application requires `%L`-mode arguments. Thus `S undefined` and `S inf` are rejected in `%L` positions.
- **Inductive elimination (`T_Ind`, `lp.ott:728-734`):** Scrutinizing an `%L`-mode inductive value binds the case binder and all constructor fields of strictly positive inductive constructors in `%L` mode.
- **Logical equality reflection (`E_Reflect`, `lp.ott:553-561`):**
  ```
  G0 |- P B : TYPE    G |- L b : (a1 =^theta a2)    G |- P a1 : A    G |- P a2 : A
  --------------------------------------------------------------------------------  E-Reflect
  G ; G0 |- a1 ~ a2 : A
  ```
  The proof witness `b` and its instantiated arguments must be well-typed in `%L` in the **outer context `G`**, excluding all binders introduced by congruence coercions (`G0`).
- **Irrelevant logical application congruence (`E_AppCongIrrel`, `lp.ott:626-638`):**
  ```
  G |- L a1 : A    G |- L a2 : A    G |- L b1 ~ b2 : Pi (x : (I, L) A). B
  -----------------------------------------------------------------------  E-AppCongIrrel
  G |- L b1 [a1] ~ b2 [a2] : B[a1/x]
  ```
  Two applications of equal functions taking an irrelevant `%L` argument are nominally equal whenever both arguments belong to `%L` in the outer context `G`.

## 4. GHC Core Representation

### 4.1 Zero-Heap-Overhead Flag Encoding

`GHC.Types.Var` defines:

```haskell
data TerminationMode
  = LogicalMode       -- ^ %L (System DE L)
  | ProgrammaticMode  -- ^ %P (System DE P, default)
  deriving (Eq, Ord, Show, Data)
```

`TerminationMode` is attached to the three existing binder/arrow flags without adding fields to `Type` or `IfaceType`:

| Core construct | Flag type | `%P` binary tags (unchanged) | `%L` binary tags |
|---|---|---|---|
| `ForAllTy` | `ForAllTyFlag` | `0` (`Required`), `1` (`Specified`), `2` (`Inferred`) | `3` (`Required %L`), `4` (`Specified %L`), `5` (`Inferred %L`) |
| `DepFunTy` | `DepFunTyFlag` | `0` (`DepFunVisible`), `1` (`DepFunInvisible`), `2` (`DepFunInferred`) | `3` (`Visible %L`), `4` (`Invisible %L`), `5` (`Inferred %L`) |
| `FunTy` | `FunTyFlag` | `0` (`FTF_T_T`), `1` (`FTF_T_C`), `2` (`FTF_C_T`), `3` (`FTF_C_C`) | `4` (`FTF_T_T_Mode LogicalMode`) |

Backward-compatible bidirectional pattern synonyms (`Required`, `Specified`, `Inferred`, `DepFunVisible`, `DepFunInvisible`, `DepFunInferred`, `FTF_T_T`) default to `ProgrammaticMode` on construction and match either mode on destruction. Existing `.hi` files for programmatic modules remain byte-identical.

### 4.2 Zero-Cast Lambda Typing and Coercion Symmetry

Coercions in System FC are symmetric (`SymCo`). If Core introduced `%L` lambdas by casting a `%P` lambda via a representational `ForAllCo` / `DepFunCo` / `FunCo`, `SymCo` would invert `%P ~R %L` into the unsound coercion `%L ~R %P`.

To prevent this without breaking coercion symmetry:

1. `Var` (`TyVar`, `TcTyVar`, `Id` — encapsulated in `GHC.Types.Var`) stores `varTermMode :: !TerminationMode` (defaulting to `ProgrammaticMode`).
2. `mkLamType` (`GHC.Core.Utils`) reads `varTermMode v` directly when forming `ForAllTy`, `DepFunTy`, or `FunTy`. Thus `Lam v body` has a `%L` type with **zero casts**.
3. `eqForAllVis`, `eqDepFunVis`, and `Eq FunTyFlag` require equal `TerminationMode`. Thus `forall (n %L :: N). T n` and `forall (n %P :: N). T n` are never nominally equal.
4. `lintCoercion` in `GHC.Core.Lint` requires `tmL == tmR` on `ForAllCo`, `DepFunCo`, and `FunCo` at **all roles** (Nominal, Representational, and Phantom). Sub-grading `L <= P` is realized by `T_Var` and eta-expansion, never by a coercion.

## 5. The Logical Fragment in GHC Core

### 5.1 Logical Inductive Kinds (`isLogicalInductiveTy`)

A lifted kind `K` is an inhabited strictly positive inductive logical kind if:

- `K` is an algebraic datatype `TyConApp tc args` (not a newtype, constraint, open type family, or function arrow),
- `tc` is non-empty (has at least one data constructor),
- `tc` has no GADT equality constraints or existential binders,
- Every field type of every constructor is either strictly positive recursive (`tc`) or itself a logical inductive kind (or a `%P` kind parameter `k :: Type` instantiated at a type), with no negative function arrows or coinductive/non-strictly-positive recursion.

### 5.2 Logical Closed Type Families (`isLogicalClosedFamilyTyCon`)

A type family `F` belongs to the logical fragment `%L` if and only if:

1. `F` is a **closed** type family (`ClosedSynFamilyTyCon (Just ax)`). Open type families, abstract families, and data families are always `%P`.
2. Every branch RHS calls only promoted inductive constructors, `%L` variables, or other logical closed type families.
3. **Structural termination:** Every direct or mutually recursive call to a closed family in the same SCC strictly decreases at least one inductive constructor pattern argument from the LHS of that branch (e.g., `Plus (S m) n = S (Plus m n)` decreases `m < S m`). Nullary or non-decreasing loops such as `Bad = Neg Bad` fail this check and are classified as `%P`.
4. **Constructor exhaustiveness:** For every argument position on which `F` matches a promoted data constructor, the branches cover all constructors of that inductive datatype (or end with a variable/wildcard catch-all branch). Stuck non-exhaustive closed families are classified as `%P`.

### 5.3 Logical Source Tables (`T:f`)

A lifted source function `T:f` belongs to `%L` if and only if its backing `Id` `f` carries a strict `VerdictTotal` (never `VerdictTotalAssuming` / `TERMINATING`, `VerdictNotTotal`, or `VerdictUnknown`) and is not a dead-end binding.

### 5.4 Logical Type Arguments (`isLogicalTypeArg`) and Core Expressions (`isLogicalCoreExpr`)

Given the in-scope `%L` variable set `le_logical_vars`:

- **Logical type argument (`isLogicalTypeArg`):**
  - A `TyVarTy tv` or `TermVarTy v` with `v` in `le_logical_vars` (`T_Var`).
  - A promoted inductive data constructor applied to logical type arguments (`T_Zero` / `T_Succ`).
  - A `TypeLit` (`Nat`, `Symbol`, `Char`).
  - A saturated logical closed type family (`isLogicalClosedFamilyTyCon`) applied to logical type arguments (plus `%P` kind arguments for polymorphic families such as `Append`).
  - A saturated strict-total source table `T:f` applied to logical type arguments.
  - A `CastTy ty co` whose underlying `ty` is logical.
- **Logical Core expression (`isLogicalCoreExpr`):**
  - A `Var v` where `v` is in `le_logical_vars`, or `v` is a `DataConWorkId`/`DataConWrapId` of a logical inductive type, or `v` is a top-level/global `VerdictTotal` binding (strict, non-`TERMINATING`, non-dead-end).
  - A literal `Lit l`.
  - A saturated application `App f arg` where `f` is logical and every `%L` argument is logical (`isLogicalTypeArg` for `Type`, `isLogicalCoreExpr` for values).
  - A `Cast e co` or `Tick _ e` wrapping a logical expression `e`.
  - A `Case` over a logical scrutinee whose alternatives are exhaustive and logical (binding pattern variables in `le_logical_vars`).
  - A non-recursive `Let (NonRec x rhs) body` where `rhs` is logical (extending `le_logical_vars` with `x`).

## 6. Checked Coercion Rules and Core Lint

### 6.1 `LogicalReflect` (`E_Reflect`)

`GHC.Builtin.CoercionRules.logicalReflectRule` is a checked built-in nominal `CoAxiomRule` taking zero assumption coercions and arguments `[Proxy# (witness_ty), arg_1, ..., arg_k]`.

`GHC.Core.Lint.lintLogicalReflectCo` verifies all seven invariants:

1. `proof` is a closed top-level or global `Id` (no captured local bindings or local Givens).
2. `totalityInfo (idInfo proof)` is strict `VerdictTotal` (rejecting `VerdictTotalAssuming` / `TERMINATING`, `VerdictNotTotal`, and `VerdictUnknown`).
3. `proof` is not a dead-end binding (`not (isDeadEndId proof)`).
4. `proof`'s type passes `checkLogicalProofSig`:
   - Every inductive value binder (`forall` or `foreach`) carries `LogicalMode` (`%L`).
   - Only `Type`-kinded polymorphic kind binders (`forall (k %P :: Type)`) may carry `ProgrammaticMode` (`%P`), matching `LTy_PiProg`.
   - No class constraints, equality constraints, or non-inductive domains.
   - Result type is an equality witness `lhs :~: rhs` or `lhs :~~: rhs`.
5. Every instantiated value argument `arg_i` satisfies `isLogicalTypeArg le_logical_vars arg_i`.
6. **Outer-context restriction (`G` vs `G0`):** `LintEnv` tracks `le_co_cong_vars :: !VarSet`, extending it with the bound variable whenever `lintCoercion` enters `ForAllCo` or `DepFunCo`. No free variable of `proof`, any `arg_i`, or the reflected endpoints may belong to `le_co_cong_vars`.
7. The instantiated endpoints match the coercion's `lhs ~N rhs`.

### 6.2 `LogicalAppIrrel` (`E_AppCongIrrel`)

`GHC.Builtin.CoercionRules.logicalAppIrrelRule` is a checked built-in nominal `CoAxiomRule` taking one nominal assumption `co_f :: f1 ~N f2` and two type arguments `[a1, a2]`.

`GHC.Core.Lint.lintLogicalAppIrrelCo` verifies:

1. `typeKind f1` (and `typeKind f2`) is `ForAllTy _ (Bndr x flag) _` with `isInvisibleForAllTyFlag flag` (`I`) and `forAllTyFlagTermMode flag == LogicalMode` (`%L`).
2. `typeKind a1` and `typeKind a2` both equal `varType x`.
3. `isLogicalTypeArg le_logical_vars a1` and `isLogicalTypeArg le_logical_vars a2`.
4. Neither `a1` nor `a2` mentions any variable in `le_co_cong_vars`.

### 6.3 Call-Site and Binder Linting

- `lintType` rejects any `ForAllTy` with `LogicalMode` and kind `Type` (`type_in_type_impossible`), and any `DepFunTy` whose `varTermMode` disagrees with `depFunTyFlagTermMode`.
- `lintApp` checks `isLogicalTypeArg` at every `%L` `ForAllTy` application and `isLogicalCoreExpr` at every `%L` `DepFunTy` or `%L ->` `FunTy` application.
- `lintLambda`, `lintCaseExpr`, and `lintLetBind` maintain `le_logical_vars`.

## 7. Surface Elaboration and `Totality.hs` Integration

- `GHC.Prim.reflectEq` is a wired-in identifier exported from `GHC.Prim` (no `libraries/` edits required).
- `GHC.Tc.Gen.App.tcReflectEq` intercepts `reflectEq`:
  1. Verifies the proof head is a closed top-level or imported `Id`.
  2. Checks `checkLogicalProofSig` (requiring `%L` inductive binders) and verifies every instantiated index argument with `isLogicalTypeArg` (using in-scope `%L` skolems and `%L` term binders, respecting resurrection of `forall (n %L :: N)`).
  3. Records same-module proof witnesses in `tcg_reflected_proofs`.
  4. Introduces a local Given nominal equality `lhs ~# rhs` backed by `AxiomCo logicalReflectRule`.
- `GHC.HsToCore` runs `checkModuleTotality` and attaches `TotalityInfo` verdicts to top-level Core bindings **before** `CoreDesugar` Core Lint.
- `GHC.Tc.Gen.Totality` adds dependency edges from each binding to every proof witness referenced via `LogicalReflect` in its RHS, rejecting self-reflection and mutual circular reflection cycles (`p` reflects `q` and `q` reflects `p`), and requires strict `VerdictTotal` for every witness in `tcg_reflected_proofs`.
- External totality plugins (`totalityCheckPlugin`, `VerdictTotal (PluginTotalityProv _)`) integrate seamlessly because `VerdictTotal` is the single Core-Lint trust predicate.

## 8. Migration Path from `-ferase-total-proofs`

1. **Milestone 1 (this track):** Native `%L` / `%P` syntax, Core representation, `LogicalReflect` + `LogicalAppIrrel` Core rules, Core Lint enforcement, `reflectEq`, and adversarial soundness suite.
2. **Milestone 2:** `%L`-checked inductive definitions and automatic `L`-mode synthesis for total bindings (`VerdictTotal` functions automatically usable at `%L` call sites without boilerplate), plus surface `E-AppCongIrrel` solver integration.
3. **Milestone 3:** Deprecate fast-and-loose post-hoc `-ferase-total-proofs` in favor of explicit `%L` reflection and Core-Lint-checked erasure.
