# Known limitations

This document lists the known limitations of Dependent Haskell in GHC:
programs that the sources allow, but that GHC rejects or accepts only in
part. Each entry gives the limit, the reason or the code that imposes it,
the workaround, and the status.

Each entry has a stable name, such as L1, so that other documents can refer
to it. An entry stays when GHC removes its limit. Its status then says
Implemented, and the entry records the resolution. An entry with the status
Partial or Open is a work item.

[IMPLEMENTATION-NOTES.md](IMPLEMENTATION-NOTES.md) records the design
decisions. Entry E3 there (syntactic unification) also has status Partial.

| Entry | Limit | Status |
|---|---|---|
| L1 | Promotion of a constructor with a post-field telescope | Implemented |
| L2 | A function that calls a function without a table | Implemented |
| L3 | A call without checked equations as a retained argument | Implemented |
| L4 | Prelude functions with rewrite rules | Implemented |
| L5 | A class method with a dictionary from a constraint | Implemented |
| L6 | Computation over numeric types and constants in types | Partial |
| L7 | Homogeneous equality | Implemented |
| L8 | Unlifted kinds and primitive results | Partial |
| L9 | Items deferred to upstream GHC or separate work | Deferred |
| L10 | Promotion of a retained constructor: remaining shapes | Open |
| L11 | Domains of retained binders | Open |
| L12 | Positions that do not accept `foreach` | Open |
| L13 | Pattern matching on retained values | Open |
| L14 | Calls in types that do not reduce | Open |
| L15 | Closed evaluation and imported tables | Open |
| L16 | Retained arguments | Open |
| L17 | Compiler options and backends | Open |
| L18 | Template Haskell | Open |
| L19 | Existential types | Open |
| L20 | Visible `forall` in pattern synonyms | Implemented |
| L21 | Boot and signature files | Open |
| L22 | The totality and positivity checks | Open |

## L1. Promotion of a constructor with a post-field telescope

- **Former limit:** a constructor whose context after a retained field
  contains an equality, such as
  `LTNat :: foreach (z :: Nat) -> (n ~ plus m (S z)) => Cmp m n`, or a
  retained constructor with a computed result index, such as
  `LTNatA :: foreach (z :: Nat) -> CmpA m (plus m (S z))`, could not be
  used as a promoted constructor in a type.
- **Resolution:** GHC promotes retained constructors with post-field type
  or nominal equality binders (`dcTeleBndrs`) and retained constructors with
  a result equality (`dcEqSpec`). Each retained field becomes a dependent
  `TyConBinder` whose variable replaces the runtime `Id` in later binder
  kinds, field types, and the result kind. Each post-field nominal equality
  becomes an inferred `CoVar` binder (`Phantom` role). Type-level
  applications emit a Wanted nominal equality via `unifyType` (so ill-typed
  promotions fail to type-check), and type-family LHS patterns allocate a
  fresh pattern `CoVar` quantified in `CoAxBranch.cab_cvs` (matching via
  `GHC.Core.Unify`). No interface format change is required.
- **Remaining boundary:** promotion rejects constructors with prefix contexts
  (`dcOtherTheta`) or post-field class constraints (`Show a =>`). See IMPLEMENTATION-NOTES C3
  for the exception to Proposal #547 for post-field nominal equalities.
- **Status:** Implemented (tests `DependentPromoteRetainedTele`,
  `DependentPromoteRetainedTeleFail`, and `RetainedFieldEqPromoteFail`).
  See `Note [Promoting constructor telescopes with equalities]` in
  `GHC.Core.DataCon`.

## L2. A function that calls a function without a table

- **Sources:** the thesis (section 3.3.3): "Idris embraces partiality, but then
  refuses to evaluate partial functions during type-checking. Dependent Haskell,
  on the other hand, does not care about totality." GHC Proposal #378 makes a
  call that GHC cannot reduce equal only to itself.
- **Former limit:** a function whose equation calls a function without
  checked equations got no table. A data declaration then saw only the
  opaque head `U:f`, and no equation of `f` reduced, also the equations
  that did not make the call.
- **Intended rule:** `f` gets its table, and the call becomes the opaque head
  `U:g`. The closed evaluator still runs first, and the table is only the
  fallback, so a call that reduces today still reduces.
- **Former workaround:** give the helper checked equations, or move the
  uncovered case into a separate function. GHC no longer needs this.
- **Status:** Implemented. `GHC.Tc.Gen.SourceTable.uninterpEquationTables`
  publishes checked structural equations directly on the opaque head `U:f`
  (referencing uncertified callees via their opaque `U:g` families) without
  installing a `T:f` table. Closed calls still run `ClosedEval` first, and
  body withholding (`withholdSourceBodies`) strips equations from `U:f` when
  the export list hides the body of `f`.

## L3. A call without checked equations as a retained argument

- **Sources:** GHC Proposal #378 (section "Dependent application and the
  Static Subset") allows `f (reverse xs)` as an argument: "reverse equals only
  itself and xs equals only itself".
- **Resolution:** Under `-XDependentTypes` (or with an active type-checker
  plugin), a saturated call of a top-level function `g` without checked
  equations is accepted as a retained `foreach` argument. Its index is the
  opaque closed family application `U:g args`, recorded via `UninterpTableId`
  so Desugar, Simplifier, CorePrep, Core Lint, and interface unfoldings keep
  the same index across passes and modules. Two distinct uncertified calls
  never unify, and body withholding (`WithheldBodyId`) stays preserved.
- **Status:** Implemented (tests `RoadmapDependentProductsUncertifiedCall`,
  `NativeRetainedScrutineeUncertified`, `DependentUninterpEquations`, and
  `DependentUninterpMismatchFail`).

## L4. Prelude functions with rewrite rules

- **Former limit:** when rewrite rules were on (`-O1` and `-O2`),
  GHC refused a proof that used the equations of `map` or `(++)` from
  `Prelude` (GHC-83605). For example, this proof compiled at `-O0` and failed
  at `-O1`:

  ```haskell
  l :: forall (f :: Bool -> Bool) (x :: Bool) (xs :: List Bool).
       map f (x : xs) :~: (f x : map f xs)
  l = Refl
  ```

- **Resolution:** GHC trusts the rewrite rules of the GHC boot libraries,
  for example base, as it does for closed calls. So `l` compiles at `-O0`,
  `-O1` and `-O2`. A trusted rule can make a call diverge or raise an
  exception where its equations give a value, but it never makes the call
  return a different value. So the guarantees hold up to divergence, as the
  guarantees of Haskell do. See `Note [Rewrite rules and final-Core tables]`
  in `GHC.Tc.Gen.SourceTable`.
- **Still refused:** an unverified user rule, that is a rule outside the boot
  libraries whose left-hand and right-hand sides do not normalize to
  equivalent open Core expressions under the checked source definitions (or
  whose right-hand side reaches a function with an unverified rule). User
  rules that verify equationally under `GHC.Core.OpenWhnf.openExprEqM` (with
  exhaustive splitting on small finite nullary-constructor datatypes such as
  `Bool`) and across their transitive RHS closure are accepted at `-O1`/`-O2`,
  together with the checked mapper shapes (identity, cons, and composition
  traversals). Unsound rules such as `map f xs = []`, `build g = []`, or
  `double n = S (double n)` remain refused (GHC-83605). See
  `Note [Equational verification of user rewrite rules]` in
  `GHC.Tc.Gen.SourceTable`.
- **Status:** Implemented for boot-library rules and equationally verified
  user rules (tests `NativePreludeRulesProof`, `VerifiedUserRulesLocal`,
  `VerifiedUserRulesImported`, `UnverifiedUserRuleLocalFail`,
  `UnverifiedUserRuleTransitiveFail`, `NativePreludeUserRule`,
  `NativePreludeBuildRule`, `NativePreludeLocalBuildRule`,
  `NativeClosedCallBuildRule`, and `NativeClosedCallBuildRuleImported`).

## L5. A class method with a dictionary from a constraint

- **Former limit:** GHC did not reduce a class method in a type when the
  method got its dictionary from a constraint. For example:

  ```haskell
  class Size a where
    size :: a -> Nat

  g :: Size a => foreach (x :: a) -> Vec (size x) Char -> Int
  ```

  With an instance `Size Bool`, GHC rejected the call `g True v` with
  GHC-83605, and `let t = True in g t v` failed with GHC-83865 because
  `size @Bool $dSize t` did not reduce.
- **Resolution:** `ClassAppTy` and `IfaceClassAppTy` support ground,
  polymorphic, constrained, and multi-parameter class instances,
  reducing class methods in types through certified instances and
  verified superclass dictionary projections. A checked method equation can
  return the boxed machine integer from an `I#` literal. Its interface
  preserves the integer and the selected instance method. A checked unary
  call reduces when exact known instance evidence is available. A
  caller-supplied rigid dictionary stays abstract, and curried and
  method-polymorphic indices remain abstract.
- **Same-module instances:** A closed call can inspect a checked class
  dictionary with superclass fields. `LocalOrdDefaults` checks stock
  `compare`, inherited `min`, and an overridden `max`.
  `LocalOrdDefaultRule` checks the rewrite rule restriction.
- **GADT branches:** An equality-only branch can fix a rigid type argument
  before dictionary selection. Written and inferred arguments use the same
  equality solver. A lexical class dictionary keeps its identity.
  `NativeScopedRigidHeader` exercises both paths.
- **Method headers:** A unary method can use reordered specified and
  required class arguments in a type. Source equations use the checked
  selector telescope to recover the class predicate and its instance. An
  eligible rigid dictionary stays in the index as an opaque method
  application. The `NativePromotedClassHeader` and
  `NativeScopedRequiredHeader` tests check both ground and scoped calls.
- **Curried scoped calls:** `ClassAppTy` holds the selected dictionary and
  the first operand. Ordinary applications check each following operand
  against the next unrestricted argument type. The result remains abstract.
  `NativeScopedBinary` checks `(==)`, `max`, and `(<>)` across interfaces.
- **Polymorphic scoped methods:** The selector telescope identifies the
  arguments for the class and the method. Core passes the dictionary between
  these arguments. The interface stores both groups in the existing argument
  list. `NativeScopedHigher` checks `fmap` and a method with a polymorphic
  kind across interfaces.
- **Status:** Implemented.

## L6. Computation over numeric types and constants in types

- **Former limit:** a function over `Int`, `Word`, or `Integer` did not
  compute in a type. With `addOne :: Int -> Int` and `addOne x = x + 1`, the
  type `addOne 2` stayed stuck, a closed call with an `Int` argument stayed
  stuck, and GHC refused a closed call with an `Int` result, such as
  `length [True, False, True]` (GHC-70565).
- **Resolution:** the closed evaluator supports `Int`, `Word`, and small
  `Integer` values (`'IS n#`) as arguments and results, also in lists,
  together with `fromIntegral`, numeral-first `List Int` equalities (such as
  `[2, 4, 6] :~: doubleAll [1, 2, 3]`), and user `Num` instances whose
  `fromInteger` uses guards or `if` expressions. An `Int` value in a type is
  `'I# n#`, as for an `Int` numeral. So `addOne 2` reduces to `3`,
  `fromInt 2` to `S (S Z)`, and `length [True, False, True]` to `3`. A
  numeral operand takes the kind that the function expects. An operand with
  a kind signature, such as `compare (2 :: Natural) (3 :: Natural)`, is
  accepted. See `Note [Int values in closed calls]` in `GHC.Tc.Gen.ClosedEval`.
  A promoted list of numerals at kind `List Int`, such as `[1, 2, 3]`, is a
  list of `Int` values, so `doubleAll [1, 2, 3]` reduces to `[2, 4, 6]`.
  See `Note [Kind-checking explicit lists]` in `GHC.Tc.Gen.HsType`. A
  nullary `Int` constant works both bare and as an argument to a closed call
  over `Int` (for example `two :~: 2` and `addOne two :~: 3`), 0-ary
  algebraic top-level constants unfold bare and under functions in types (both
  same-module and imported with `(..)` at `-O1`/`-O2`, keeping withheld and
  missing-body imported constants opaque as `TermVarTy` with matching retained
  arguments), and calls of total functions returning dependent pairs
  (`some` and retained-field datatypes) reduce in types (`DepPairInType`).
- **Literal conversion:** A ground integer literal can use the selected
  `Num.fromInteger` through closed evaluation when no registered conversion
  applies. A negative literal at an abstract `Num` kind stays in a
  `NegativeLiteral` application. The solver reduces it at `Int`, `Word`,
  `Integer`, `Float`, or `Double` and checks the target platform. A
  standalone overloaded string uses closed readback or the opaque
  application of the exact selected worker, such as `pack` for `Text`.
- **Specialisation at `Natural`:** A `Num`-polymorphic function called at
  `Natural` reduces, as it does at `Int` (test `NaturalSpecialisedCall`).
- **Still open / boundaries:** A specialization at a user `Num` instance
  stays unreduced. For example, `addP (M 2) :~: M 3` reports GHC-70565,
  because the argument of a closed call must be a literal of a supported
  kind. `NegativeLiteral` stores its target kind
  and magnitude. A user instance reduction would also need evidence for
  the selected dictionary and its method result. Equal inputs to the
  same opaque string worker give equal indices. Different inputs require
  separate evidence.
- **Status:** Implemented for closed evaluation, bare and imported 0-ary
  constant unfolding, and dependent-pair calls (tests `NativeClosedCallInt`,
  `NativeListIntLiteral`, `DepPairInType`,
  `RoadmapFunctionPromotionConstant`,
  `RoadmapFunctionPromotionIntConstant`,
  `RoadmapFunctionPromotionImportedConstant`,
  `TopLevelConstantTypeMismatch`, `BareTopLevelConstant`,
  `BareTopLevelConstantImported`, `BareTopLevelConstantWithheldFail`,
  `BareTopLevelConstantNonTotalFail`,
  `RoadmapClosedTermEvaluatorWord`,
  `RoadmapClosedTermEvaluatorInteger`,
  `RoadmapClosedTermEvaluatorNumeralFirst`,
  `RoadmapClosedTermEvaluatorFromIntegral`, and
  `RoadmapPromoteLiteralsUserNumIf`, and `NaturalSpecialisedCall`). The items under **Still open /
  boundaries** remain open.

## L7. Homogeneous equality

- **Sources:** the ICFP 2017 specification paper uses a homogeneous
  equality. GHC issue #17368 tracks homogeneous equality in GHC.
- **Former limit:** the primitive equality `~#` in Core was
  heterogeneous, with kind
  `forall k1 k2. k1 -> k2 -> CONSTRAINT ZeroBitRep`.
- **Resolution:** Core primitive equalities `~#`, `~R#`, and `~P#` each
  bind one shared kind (`forall k. k -> k -> CONSTRAINT ZeroBitRep`).
  Heterogeneous intermediate solver equalities keep both endpoints
  during typechecking and split into a kind coercion plus a homogeneous
  coercion before Core output (see [CORE.md](CORE.md), section 5.1).
- **Status:** Implemented (tests `RoadmapHomogeneousEquality`,
  `HomEqUnliftedKindDeferred`).

## L8. Unlifted kinds and primitive results

- **Former limit:** inferred kinds of closed family parameters and results
  had sort `Type`. An equation could use a promoted constructor of an
  unlifted datatype when the declaration supplied its kind explicitly.
- **Resolution:** under `DependentTypes`, inference starts with a kind
  metavariable of sort `TYPE r` at each unannotated parameter and result.
  The equations constrain `r`. Kind generalisation defaults an
  unconstrained `r` to `LiftedRep`. See `Note [Unlifted kinds under
  DependentTypes]` in `GHC.Tc.Gen.HsType`. Open evaluation reads back
  supported primitive literals in the same form that the type checker
  uses for source literals. See `Note [Open primitive literal results]`
  in `GHC.Core.OpenWhnf`.
- **Coverage:** `RoadmapInferPromotedUnboxedKinds` checks unboxed tuple and
  sum type patterns, promoted unlifted datatypes and newtypes, and a
  kind-polymorphic identity family. `NativeOpenPrimitiveReadback` checks
  open results at `Int#`, `Word#`, `Char#`, `Float#`, and `Double#`. It
  also checks boxed `Float` and `Double` results, including the sign of
  zero returned through a primitive helper. The pair tests cover an ordinary
  decimal that desugars to a boxed literal and explicitly boxed negative
  zero. The checked pair equation leaves a `negate` call opaque.
  `NativePromotedUnboxedSumIface` checks matching through an interface,
  also with a sum field in an unlifted datatype or newtype. It checks
  source and Template Haskell spellings, ordinary sum syntax with
  `DependentTypes` disabled, and representation-polymorphic runtime
  binder diagnostics.
- **Boundary:** Fixed-width primitive type literals, from `Int8#` through
  `Word64#`, still report GHC-51819. Their kinds are available in closed
  families. Adding values at these kinds requires a type representation
  and interface encoding decision.

## L9. Items deferred to upstream GHC or separate work

- **Internal AST unification and non-argument type syntax (`#25121`,
  `#24159`):** Merging `HsExpr` and `HsType` into one AST and allowing
  bare type syntax outside argument positions remain deferred to upstream
  GHC merges to avoid broad ecosystem and merge-conflict breakage (see IMPLEMENTATION-NOTES E3).
- **Invisible `@a` binders in pattern synonyms (`#27642`):** Tracked
  upstream in GHC.
- **Fixed-width sized primitive type literals (`Int8#` through `Word64#`):**
  Still rejected with GHC-51819 (see L8) pending an upstream type
  representation and interface encoding decision.
- **Dependent Core formalization and termination modalities:** The
  mechanized soundness proof in `dependent-haskell-core` covers the core
  fragment; extending mechanization and termination-modality work beyond
  that kernel is tracked separately while Core Lint checks the compiler IR.

## L10. Promotion of a retained constructor: remaining shapes

- **Limit:** a retained constructor cannot appear in a type when it has a
  strict positional field, a class context, or, after a retained field, an
  implicit parameter or a constraint variable in its context. Examples:
  `MkT :: foreach (n :: Nat) -> !Int -> T` (GHC-83605) and
  `MkC :: Show b => b -> C` (GHC-28374). A data family instance cannot
  match a promoted retained constructor that carries equalities.
- **Retained records:** A retained record with several constructors is
  accepted only when every constructor starts with the same retained field.
  A field that a retained and an ordinary constructor share is rejected at
  the declaration (GHC-83605, "A retained record must start with its only
  retained field"). For example,
  `data R = MkR { len :: Nat, vec :: Vec len Int } | MkS { other :: Int }`.
  A retained field that is not the first field of a record is also not
  available to later fields (GHC-45510). For example,
  `data R = MkR { tag :: Bool, len :: Nat, vec :: Vec len Int }`.
- **Where:** `promotedRetainedConFields` and `promotedRetainedConTelescope`
  in `GHC.Core.DataCon`; data instance patterns in `GHC.Tc.TyCl.Instance`.
- **Workaround:** make the fields lazy, or use record syntax.
- **Status:** Open (test `PromotedRetainedStrictFail`). L1 and
  IMPLEMENTATION-NOTES C1, C3 and C5 describe the shapes that work.

## L11. Domains of retained binders

- **Limit:** a `foreach` binder or a retained field cannot have a newtype
  domain or an unboxed domain (GHC-83605). Example:
  `newtype N = MkN Int; f :: foreach (n :: N) -> Int`. A binder with domain
  `Type` works only in a complete value signature. A strictness or `UNPACK`
  annotation in a binder domain, such as `foreach (n :: !Nat)`, is a type
  error. A retained field that a later field type mentions stays boxed;
  see `Note [Unpacked ordinary fields in retained constructors]` in
  `GHC.Core.DataCon`.
- **Reason:** Proposal #378 does not require the newtype restriction. See
  `Note [No newtype domains for retained binders]` in `GHC.Core`.
- **Workaround:** retain the field of the newtype. Use `TypeRep a` for a
  `Type` domain outside a value signature.
- **Status:** Open.

## L12. Positions that do not accept `foreach`

- **Limit:** GHC rejects `foreach` in these positions:
  - a kind, for example `forall (a :: foreach (b :: Bool) -> Bool). Proxy a`
    (GHC-43582);
  - an expression signature, for example
    `(f :: foreach (n :: Nat) -> Vec n Int -> Int) Z VNil`. A signature of a
    `let` binding works;
  - the inferred type of a binding without a signature, for example `h = f`;
  - a `SPECIALISE` pragma;
  - a higher-rank `forall` under a `foreach` binder in a constructor field
    or a quantified constraint, for example
    `MkD :: foreach (n :: Nat) -> (forall a. a -> Vec n a) -> D`;
  - a type family constraint on a `foreach` index, for example
    `h :: foreach (n :: Nat) -> C n => Int`, and a constrained family whose
    class domain cannot be abstracted over the index;
  - a dependent sum whose captured variables include a coercion variable, a
    duplicate name, or a binder of a non-lifted or leaked kind
    (`RetainedSumContext`; not currently reproduced).
    A dependent sum works in a function signature, a constructor field, a
    `let` signature, a class method signature, a closed type family
    equation and an expression annotation (test `DependentSumSites`);
  - a record field that a later field type mentions, in a `data`
    declaration with a parameter whose kind is not `Type` (GHC-83605), or
    in a `data instance` (GHC-45510). For example,
    `data M (m :: Nat) = MkM { len :: Nat, vec :: Vec len Int }`.
  Some impredicative instantiations at retained types are also rejected.
  An equality between retained function types is rejected when the
  function-valued domains differ and the body uses the binder. For example,
  with `type family Id a = a`, a function of type
  `(foreach (g :: Nat -> Id Nat) -> Proxy' g -> Int) -> (foreach (g :: Nat -> Nat) -> Proxy' g -> Int)`
  is rejected with GHC-83865. The same function without `Proxy' g` in the
  body is accepted. A type `case` is rejected in an expression annotation
  (GHC-97233), a class method signature and a lambda pattern signature.
- **Where:** `GHC.Rename.HsType`, `GHC.Tc.Gen.HsType`, `GHC.Tc.Gen.Sig`,
  `GHC.Tc.Utils.Unify` and `GHC.Tc.Validity`.
- **Workaround:** give the binding a signature, or move the `foreach` to a
  value signature.
- **Status:** Open.

## L13. Pattern matching on retained values

- **Limit:**
  - A `case` on a `foreach` value does not give the branch the equality
    `t ~ 'C fields`. So a law over
    `Con :: foreach (k :: Nat) -> Args (arity k) n -> Tm n`, such as
    `sizeTm (shiftTm t) :~: sizeTm t`, does not type-check
    (`RetainedConstructorCoverage`).
  - A literal or constructor pattern on an opaque retained field, such as a
    retained `Int`, is rejected.
  - Some equation shapes need a variable or a wildcard for a retained
    argument. A strict prefix pattern before a retained context is rejected
    when later value patterns follow (`RetainedContextPattern`). A result
    that needs a wrapper after the patterns is rejected
    (`RetainedResultWrapper`; not currently reproduced).
  - An expression signature inside a dependent case branch does not see the
    refinement of the scrutinee that it names. The same claim in the
    signature of a helper works. For example:

    ```haskell
    isZ :: Nat -> Bool
    annotated :: foreach (t :: Nat) -> Bool
    annotated t = case t of
      Z -> case (Refl :: isZ t :~: True) of Refl -> True   -- GHC-83865
      S _ -> True

    need :: foreach (t :: Nat) -> isZ t :~: True -> Bool
    need _ Refl = True
    helper :: foreach (t :: Nat) -> Bool
    helper t = case t of { Z -> need t Refl; S _ -> True }  -- accepted
    ```
  - Nested patterns on a retained field together with a later linear
    argument are rejected (test `NativeNestedRetainedLinearFail`).
  - A type-level `case` cannot match a nested pattern on a constructor with
    retained fields, for example `case m of { Just (MkBox Z) -> Int; _ -> Char }`.
  - The pattern-match checker can report a missing alternative that the
    branch cannot reach, when a Given mentions a family call such as
    `plus n m` (`Note [Kind-dependent variables of a dependent case]` in
    `GHC.Tc.Gen.Match`; not currently reproduced).
  - A record update is rejected for a field that a retained constructor and
    an ordinary constructor share (`RetainedRecordUpdate`). Not reproduced:
    GHC rejects the declaration of such a record first (see L10).
- **Where:** `GHC.Tc.Gen.Match`, `GHC.Tc.Gen.Pat`, `GHC.Tc.Gen.HsType`
  (type `case`) and `GHC.Tc.Gen.Expr` (record update).
- **Workaround:** bind a retained field with a variable, and match the
  remaining arguments inside the constructor branch.
- **Status:** Open.

## L14. Calls in types that do not reduce

- **Limit:** these functions compile, but their calls stay opaque in types:
  - a match on a field whose index is computed, for example
    `f (Con _ ANil)` with `Con :: foreach (k :: Nat) -> Args (arity k) n -> Tm n`
    (explicit equality-binder telescopes, such as
    `Con :: foreach (o :: Op) -> (s ~ sortOf o) => Args (arity o) -> Tm s`,
    now build indexed source tables; see test `RetainedSortedDesc`);
  - an alias `g = f` that the simplifier creates at `-O1` for a non-indexed
    source table (late indexed source tables take desugared rows and preserve
    aliases; see test `DesugaredRowsCse`);
  - a mutually recursive group in which one function needs a result-case
    continuation, and mutually recursive large eliminations;
  - a recursive local function, for example `sz n = go n where go (S m) = S (go m)`
    with the open call `sz (S n) :~: S (sz n)` (GHC-83865). The closed call
    reduces. A non-recursive local function that applies a constructor
    reduces (test `LocalConstructorFunction`);
  - a large elimination that a GHCi `let` defines (a declaration works);
  - a non-structural local function in a module with `-XStrict`, `-fhpc`
    or a `SPECIALISE` pragma: GHC refuses it instead of using the opaque
    head (`TcRnNoSourceTable`, GHC-83865 or GHC-68947; compare L2). A soundness check causes this limit. Under
    these options the compiled code can disagree with the open evaluator, so
    GHC does not demote the function. See
    `Note [Fallback for uncertified local source functions]` in
    `GHC.Tc.Gen.SourceTable`. This is a design item, not a missing case
    (tests `NativeSameModSpecialisePlug` and `NativeSameModHpcReject`);
  - a call of a function with a class constraint, such as
    `szN :: Show a => a -> Nat -> Nat`, when an argument is open
    (`szN True n :~: S n`, GHC-68947). A closed call reduces. Also a class
    method call as a retained index that a later type must reduce, and an
    instance method of the same module as a retained index (compare L5);
  - a function-valued argument that mentions a rigid variable, for example
    `app (kon y) Z :~: y`;
  - a call of an imported library function through a synonym parameter,
    for example `type Space (c :: Char) = isSpace c` with
    `Space ' ' :~: True` (GHC-83865). The direct call `isSpace ' ' :~: True`
    reduces;
  - a call of an imported function without a source table, such as
    `Data.Char.toUpper`, `toLower`, `isDigit` or `isSpace`, when the
    argument is not closed. A closed call reduces
    (`toUpper 'a' :~: 'A'`). An open call with a Given does not reduce:
    `(c ~ 'q') => toUpper c :~: 'Q'` reports GHC-05617. So a constraint
    such as `(toUpper c ~ uc, KnownChar uc)` does not reduce for a known `c`
    that arrives later;
  - a polymorphic function at an existential package whose payload
    mentions a stuck type family (GHC-91028). For example, with
    `type family H (n :: Nat) :: Nat` and
    `type HiddenH = exists (b :: Nat) | Flag (H b)`, the binding
    `hh :: HiddenH; hh = undefined` reports GHC-91028
    (`Note [Closed existential packages in type inference]` in
    `GHC.Core.Type`);
  - a synonym in a mutually recursive group that contains a class, when the
    synonym has no complete kind signature and its kind needs inference. For
    example, a group of `type S3 = Map (Either Dummy)`, a class `C` and
    `data Dummy = forall a. C a => Dummy a` reports GHC-83865
    (`Unmatchable` against `Matchable`). A group with only data
    declarations works. Kind inference for synonyms covers only a singleton
    group (`GHC.Tc.TyCl`). Give the synonym a complete kind signature.
- **Where:** `GHC.Tc.Gen.SourceClosure`, `GHC.Tc.Gen.SourceTable`,
  `GHC.Tc.Gen.OpenTypeEval` and `GHC.Tc.Module`.
- **Status:** Open.

## L15. Closed evaluation and imported tables

- **Limit:**
  - A call that needs closed execution is an error in a typed quotation
    (GHC-70565, "Closed calls in types are only supported outside quotations
    and splices"). The same call in a signature outside the quotation works.
  - An imported function without a source table, such as `Data.Char.toUpper`,
    reduces only in a closed call. See L14.
  - With `ExplicitLevelImports`, GHC rejects a closed call of an imported
    function in a type when the call needs closed execution (GHC-70565). A
    call with checked equations works.
  - The JavaScript external interpreter cannot run a closed call of the
    same module.
  - An importer's orphan rewrite rule on a boot-library function, such as
    `map`, is not checked against a closed call that the provider computed.
  - A package that is rebuilt in place, with the same unit id and ABI hash
    but a changed function body, can leave stale tables in its importers.
- **Where:** `GHC.Tc.Gen.ClosedEval` and `GHC.Tc.Gen.ImportedTable`.
- **Workaround:** rebuild the importers after an in-place rebuild.
- **Status:** Open.

## L16. Retained arguments

- **Limit:** a binding from an earlier GHCi command cannot be a retained
  argument. Under `Strict`, an immediate lambda application cannot be a
  retained argument. A function-valued retained argument must be an
  unrestricted local function or a named unary function with checked
  equations.
  A constructor application is rejected as a retained argument when the
  result type mentions the argument (GHC-83605, "GHC cannot use this
  expression as a retained index"). The constructor can have a retained
  field or be an ordinary constructor of an unindexed type. For example:

  ```haskell
  data R where
    Leaf :: R
    Node :: foreach (k :: Nat) -> R -> R

  law :: foreach (t :: R) -> isLeaf t :~: isLeaf t
  law _ = Refl

  bad  :: isLeaf (Node Z Leaf) :~: isLeaf (Node Z Leaf)
  bad  = law (Node Z Leaf)      -- rejected
  bad2 :: isLeaf Leaf :~: isLeaf Leaf
  bad2 = law (Leaf :: R)        -- rejected
  ```

  The call `ignore (Node Z Leaf)` is accepted when the result type does not
  mention the argument. An ordinary constructor of a type with an index,
  such as `law2 Leaf2` with `Leaf2 :: R2 n`, is accepted.

  A call of an ordinary function is rejected as a retained argument in the
  step function of a typed lambda calculus. The beta clause `Stepped (substE LZ e2 body) Refl` fails
  (GHC-83605, "GHC cannot use this expression as a retained index"). With
  `let e' = substE LZ e2 body`, the solver does not refine `eval` through
  the dependent case (GHC-05617). The test `TerminatingStlcEval` covers
  only the three clauses without the beta step.
- **Workaround:** in a module, bind the index with `let m = S Z in f m ...`.
  This also fails in GHCi (GHC-83865). Write the index inline in GHCi.
- **Status:** Open.

## L17. Compiler options and backends

- **Limit:** a module with native dependent Core rejects
  `-fwrite-if-simplified-core` (GHC-47213), profiling (`-prof`,
  `-fprof-auto`, `-fprof-callers`, `-fprof-late`), an active `latePlugin`,
  and the JavaScript backend. Opaque call refinement is rejected under
  `-fhpc`, `-prof` or source notes. An `INLINE` or `INLINABLE` pragma whose
  template contains unsupported retained Core is an error (GHC-92256; the
  check is in `GHC.HsToCore.Binds`; not currently reproduced).
- **Where:** `GHC.Driver.Main.Hsc`, `GHC.Driver.Main.Compile` and
  `GHC.HsToCore.Binds`.
- **Status:** Open (test `NativeUnsupportedOptionFail`).

## L18. Template Haskell

- **Limit:**
  - A typed quotation cannot contain a `foreach` signature. In a quotation,
    a dependent `case` does not refine, and constructor equations with later
    retained arguments are rejected. An untyped quotation cannot contain a
    constructor pattern in a type `let`.
  - `reify` succeeds for a retained constructor with a strict or unpacked
    field. But `reify 'MkT` returns a `DataConI` in which a `foreach` binder
    is an ordinary arrow, while `reify ''T` shows the `foreach`. The
    `DataConI` type loses the binder. A retained type that contains a scoped
    dictionary or a term application has not been probed.
  - Template Haskell has no representation for a class method header, or
    for a modifier other than an arrow modifier.
- **Where:** `GHC.Tc.Gen.Splice`, `GHC.Rename.HsType` and
  `GHC.Tc.Errors.Ppr` (`RetainedStaging`).
- **Status:** Open.

## L19. Existential types

- **Limit:** these parts of draft proposal #473 and of #523 are missing:
  - the implicit opening of `c /\ t` in every scope;
  - `Witness` applied to an expression;
  - an `exists` body of a kind other than `Type`;
  - substitution of `let`-bound variables in the type of a `let` expression;
  - the `@Pack` form with `(/\#)`;
  - a constructor whose result index uses a later type binder under a type
    constructor, or whose index changes kind without being the binder itself
    (GHC-83605, "the result index cannot use this later type binder"). For
    example, `AtM :: foreach (n :: Nat) -> forall (i :: Fin n) -> AtM n (Just i)`.
    The direct form `At n i` works.
- **Workaround:** use `withEvidence`, `discardEvidence` or a `MkCPair`
  match to open a pair. Write `Pack @w` to give a witness.
- **Status:** Open. The users guide section on existential types lists
  the same items.

## L20. Visible `forall` in pattern synonyms

- **Former limit:** a pattern synonym signature could not have a context or a
  late existential after a value arrow (GHC-83607). Example:
  `pattern Context :: Int -> forall a -> Show a => a -> T a`.
- **Resolution:** `PatSynLateStep` records interleaved value arguments, late
  universals, late existentials, and late provided contexts in signature order
  (and serializes them in `.hi` under `hiVersion 86`). Late binders in the
  result are late universals (checked for injective determination by the
  result); late binders absent from the result are late existentials (checked
  for binding in the RHS pattern). Late provided contexts enter scope only for
  later argument patterns and the match body, not earlier arguments.
- **Remaining boundary:** a late universal binder that occurs in the result
  only under a non-injective type family (or whose kind mentions an
  existential) remains rejected with GHC-83607. L9 lists invisible `@a`
  binders.
- **Where:** `specs/vdq-pattern-synonyms.md`, section 3.1 and Q1.
- **Status:** Implemented (tests `PatSynLateSteps`, `PatSynLateStepsO2`,
  `PatSynVisForAllTh`, `PatSynVisForAllLateAmbiguous`,
  `PatSynVisForAllLateScopeFail`, and `PatSynVisForAllLateUnboundExFail`).

## L21. Boot and signature files

- **Limit:** a type family with class constraints in its kind cannot be
  declared in an hs-boot file or a Backpack signature.
- **Where:** `GHC.Tc.TyCl`.
- **Status:** Open.

## L22. The totality and positivity checks

- **Introduction:** `-ddump-totality` shows the verdict of each binding and
  each non-positive datatype. `-Wnon-positive-datatypes`,
  `-Wnon-total-bindings` and the group `-Wnon-total` warn about them.
  `-fwrite-totality` records the verdicts in the interface. A run over
  `dependent-libraries` at `-O1` finds 1442 of 2519 value bindings total.
  Every limit below gives the verdict that `-ddump-totality` shows for a
  minimal program. All verdicts are the same at `-O0` and `-O1` (except
  where a bullet says otherwise). The limits C1, C10 and C11 are design
  items. The others are open for a fix.
- **C1. An open type family in a field (design item).** An application of
  an open family, or of a closed family without equations, counts as an
  occurrence of every type constructor. The reason is sound: another module
  can add a `type instance` that gives a negative occurrence. It also holds
  behind a container at an existential variable. The users guide documents
  the rule under `-Wnon-positive-datatypes`.

  ```haskell
  type family MorEq (a :: Type) (f :: a) (g :: a) :: Type
  newtype EqMor a (f :: a) (g :: a) = MkEqMor (MorEq a f g)
  data InitialMor a where
    MkInitialMor :: forall a (u :: a). (foreach (v :: a) -> EqMor a v u) -> InitialMor a
  ```

  `-ddump-totality`: `datatype EqMor: non-positive` and
  `datatype InitialMor: non-positive`. The same container at universal
  parameters is accepted.
- **C2. An existential of a kind that can hold types, in an index-only
  position.** A field is rejected when it applies a kind-polymorphic
  existential variable to an argument that carries another such variable,
  or when it uses a promoted constructor of such variables. This holds also
  when the position cannot hold a value.

  ```haskell
  data Assoc a where
    MkAssoc :: forall a (op :: a -> a -> a). (foreach (x :: a) -> op (op x x) x :~: x) -> Assoc a
  data PairView (u :: Type) (v :: Type) (p :: (u, v)) where
    MkPairView :: forall {u :: Type} {v :: Type} {p :: (u, v)} (x :: u) (y :: v).
                  (p :~: '(x, y)) -> PairView u v p
  ```

  Verdict: `datatype Assoc: non-positive` and `datatype PairView:
  non-positive`. The same types with a single application `op x x`, or
  with elements of a data kind such as `Bool`, are accepted.
- **C3. An indexed type with an existential index in the recursive
  occurrence and a parameter left of an arrow.**

  ```haskell
  data HC a b where
    HCFn       :: (a -> b) -> HC a b
    HCMapMaybe :: HC a b -> HC (Maybe a) (Maybe b)
  ```

  Verdict: `datatype HC: non-positive`. The type is strictly positive,
  because `HC` never occurs left of an arrow. Without `HCFn` it is
  accepted.
- **C4. The type-level form of `absurd` in a closed family.** A family
  without equations counts as opaque, also when its argument kind is empty.

  ```haskell
  type family Ev (s :: Sel) (x :: Type) (v :: Void) :: Type where
    Ev 'SelVoid x v = absurd v
    Ev 'SelId   x v = x
  data UsesEv s (v :: Void) where
    MkUsesEv :: (Ev s Int v :~: Ev s Bool v) -> UsesEv s v
  ```

  Verdict: `datatype UsesEv: non-positive`. The same family without the
  `absurd` equation is accepted. So is a variant whose equation calls a
  total function `constV :: a -> Void -> a`.
- **C5. Derived `Eq` instances are not total.** The derived `(==)` of a
  type with several constructors keeps an unreachable `patError` branch.
  For a recursive type it also recurses through the dictionary.

  ```haskell
  data E k = B | K k | T deriving (Eq, Show)
  data W = W Int deriving (Eq, Show)
  ```

  Verdict for a function `eqE x y = x == y` at `E Bool`:
  `eqE: unknown (calls ‘$c==’, which is not total (missing cases: B))`. For
  `eqW` at `W` (one constructor) it is `total`. A
  hand-written instance with the same meaning is total. Derived `Show`
  instances are `unknown` too (see C9).
- **C6. Structural recursion under an equality constraint.**

  ```haskell
  allLeavesEq :: forall a. (a ~ Bool) => Tree -> a
  allLeavesEq Leaf = True
  allLeavesEq (Node l r) = allLeavesEq l && allLeavesEq r
  ```

  Verdict: `unknown (recursion does not decrease: ‘allLeavesEq’ ->
  ‘allLeavesEq’)`. The same function without the constraint is `total`.
  The value lambda is under a `case` on the evidence, so the check does
  not see the matched value as a parameter.
- **C7. A recursive call with a rebuilt GADT node that has an equality
  field.**

  ```haskell
  data H (r :: N) where
    E :: H Z
    T :: forall {r :: N} (rr :: N). (r ~ S rr) => Int -> H rr -> H r
  data SomeH where
    MkSomeH :: H r -> SomeH

  mergeR :: H r1 -> H r2 -> SomeH
  mergeR E h = MkSomeH h
  mergeR h E = MkSomeH h
  mergeR (T x r1) (T y r2)
    | x <= y = case mergeR r1 (T y r2) of MkSomeH m -> MkSomeH (T x m)
    | otherwise = case mergeR (T x r1) r2 of MkSomeH m -> MkSomeH (T y m)
  ```

  Verdict: `mergeR: unknown (recursion does not decrease: ‘mergeR’ ->
  ‘mergeR’ -> ‘mergeR’)`. The same code with the calls
  `merge r1 h2` and `merge h1 r2`, where `h1@(T x r1)` and `h2@(T y r2)`
  reuse the matched values, is `total`.
- **C8. Coverage with a `foreach` index of an empty type.** For
  `lookupA :: AllB k bs -> foreach (i :: Fin k) -> Box (lookupVec i bs)`
  without a clause for `ANil`, `-Wincomplete-patterns` is silent, but the
  totality check says `unknown (missing cases: ANil)`. The clause
  `lookupC ANil i = case i of {}` is `total`, but then
  `-Wincomplete-patterns` warns about `case i of {}`. The warning does not
  use the Given `k ~ Zero`. With an ordinary (erased) `Fin k` argument the
  same clause gives no warning. This is a program for the bullet on the
  pattern-match checker in L13.
- **C9. Verdicts of boot-library functions.**
  - `isTrue#` is `unknown`. So `integerLt`, `Num`, `Eq` and `Ord` of
    `Integer` and `Natural` are `unknown`. A literal and `integerSignum` are
    `total`. `isTrue# (x <# y)` in a user module is `total`.
  - The `Monad` and `Applicative` instances of `IO` and `STM` are `unknown`
    (`recursion does not decrease`). `fmap` is `total`.
  - `readTVar`, `writeTVar`, `newTVar`, `readTVarIO` and `newTVarIO` are
    `unknown (uses an unsafe operation)`.
  - `unsafeShiftL` and `unsafeShiftR` of `Bits Word` are `unknown`, because
    the checker reports `uncheckedShiftL#` as an operation that can fail.
  - Per-method dictionary footprints are now tracked across functions,
    parameterized instances, and superclass chains, so calls such as
    `fromIntegral @Int @Integer`, `subtract @Int`, and `fmap` through
    `Monad IO` are `total` even when unrelated methods in those dictionaries
    are partial. `fromIntegral @Int @Int` remains `unknown` only because
    `Num Int`'s `fromInteger` calls `bigNatToWord#` (see C12).
  - `Show Int` and `Show Bool` are `unknown`.
- **C10. Productivity (design item).** The check reads a data type
  inductively. A consumer such as `countS (Cons _ xs) = 1 + countS xs` is
  `total`, and so is `mapS`. A producer of an infinite stream is not:

  ```haskell
  data Stream a = Cons a (Stream a)
  repeatS x = Cons x (repeatS x)
  ```

  Verdict: `repeatS: unknown (recursion does not decrease)`. The same
  holds for `iterateS` and for a proof by infinite recursion. The users
  guide documents that the check does not check productivity. A fix needs
  coinductive types with a guardedness or sized-type check.
- **C11. No pragma records a reviewed axiom or a trusted boundary (design
  item).** `{-# TERMINATING f #-}` on a function that calls `unsafeCoerce`
  keeps the verdict `unknown (calls ‘unsafeCoerce’ ...)`, and
  `{-# PARTIAL f #-}` gives `not total`.

  ```haskell
  {-# TERMINATING cmpNatSwapT #-}
  cmpNatSwapT :: CmpNat a b :~: o -> CmpNat b a :~: Swap o
  cmpNatSwapT Refl = unsafeCoerce (Refl :: o :~: o)
  ```

  A package that states a trusted boundary once, such as an array package
  over memory primitives, has no way to say it. The design question is a
  pragma that records its own verdict, so that a `TOTAL` caller can choose
  to accept it.
- **C12. Primitive operations and wired-in Ids.** The allow list
  `isTotalPrimOp` omits some operations that cannot fail, and wired-in Ids
  have no verdict:
  - `realWorld#` has no totality information, so `runRW#` and `runST` are
    `unknown`. The cause chain ends in `calls ‘realWorld#’, which has no
    totality information`;
  - `sizeofArray#` and `sizeofByteArray#` are `unknown (... which can
    fail)`;
  - `quotInt#` and `remInt#` by a literal other than 0 and -1 are
    `unknown`;
  - `chr` and `chr#` are `unknown`;
  - `uncheckedShiftL#` and `uncheckedIShiftRA#` are `unknown`.
- **C13. A field that calls a function whose argument type is indexed.**
  With `constI :: forall {n :: N} {a}. a -> F n -> a` (total) and
  `F` an indexed type,

  ```haskell
  data C5 n a (spec :: F n -> a) (x :: a) where
    MkC5 :: (foreach (i :: F n) -> constI x i :~: spec i) -> C5 n a spec x
  ```

  Verdict: `datatype C5: non-positive`. The same field with
  `constL :: a -> N -> a` (an unindexed argument), or without the call, is
  accepted. The cause in the checker is not located.
- **C14. Smaller findings.**
  - `-Wterminating-pragmas` reports "Binding ‘cmpNatSwapT’ is total
    assuming TERMINATING" for the function of C11, while `-ddump-totality`
    reports `unknown`.
  - An instance with an `Unsatisfiable` context has an `unknown` method
    (its body is `unsatisfiable`), although GHC never selects the
    instance. The interface lists `dfun [unknown (calls-not-total)]`. No
    caller is affected.
  - `stmRetry = retry` is `unknown` at `-O0` and `not total` at `-O1`.
- **Where:** `GHC.Tc.Gen.Totality`.
- **Status:** Open.
