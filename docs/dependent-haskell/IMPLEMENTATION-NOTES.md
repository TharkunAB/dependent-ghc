# Notes on the Implementation

This document records nine kinds of notes about how GHC implements
Dependent Haskell:

- **Ambiguities and deviations** (section B): design questions where the
  sources are silent, ambiguous, or in conflict with established practice.
  Each entry gives the sources, the resolution in GHC, the reason, and the
  status.
- **Constructor telescopes** (section C): the order of fields, equalities
  and binders in a constructor type. Each entry gives the sources, the
  resolution, the reason, and the status.
- **Extensions** (section E): decisions about extensions and the flags that
  they imply, where the sources leave the choice open. Each entry gives the
  sources, the resolution, the reason, and the status.
- **Termination** (section T): what GHC does with a function in a type
  when it has no termination proof, and how a user asserts termination.
  Each entry gives the sources, the resolution, the reason, and the status.
- **Runtime reflection** (section R): how `Typeable` and `Type.Reflection`
  show matchability, where the result differs from GHC without Dependent
  Haskell. Each entry gives the difference, the reason, and the status.
- **Matchability and coercion** (section M): where Proposal #242 matchability
  distinctions affect `Coercible` and representational equality. Each entry
  gives the difference, the reason, and the status.
- **Plugins** (section P): plugin hooks added for Dependent Haskell beyond
  Proposal #378. Each entry gives the hook contract, validation rules, and
  status.
- **Extensions beyond Proposal #378** (section X): opt-in compiler features,
  plugin APIs, totality checks, proof erasure, and diagnostics added beyond
  GHC Proposal #378 and the Serokell Dependent Haskell roadmap.
- **Known limitations** (section L): programs that the sources allow but
  that GHC does not accept yet, or accepts only in part. Each entry gives
  the limit, the reason, the workaround, and the status.

Each entry has a stable name, such as B2 or L1, so that other documents can
refer to it.

The sources have this order of precedence:

1. [GHC Proposal #378](https://github.com/ghc-proposals/ghc-proposals/blob/master/proposals/0378-dependent-type-design.rst)
   (*Design for Dependent Types*).
2. Accepted companion proposals.
3. Eisenberg's PhD thesis (2016) and the ICFP 2017 specification paper.
4. Established practice in other dependently typed languages.

When a detail of the thesis has a high cost and other languages do not
follow it, GHC follows
[Idris 2](https://idris2.readthedocs.io/en/latest/tutorial/modules.html)
and the
[Lean 4 module system](https://lean-lang.org/doc/reference/4.25.0/The-Module-System/Visibility/).
GHC already deviates from the Agda default for function bodies (see B1).

## B. Function bodies and module boundaries

Eisenberg's thesis, §4.4.6, separates the type of a function from its
body:

> If a user includes pred in an import/export list, only the name pred and
> its type are involved. On the other hand, writing pred(..) (with a literal
> (..) in the source code) in the import/export list also includes pred's
> implementation.

Proposal #378 does not discuss this topic.

### B1. Default visibility of a body

- **Sources:** The thesis rule applies to items in an export list. Agda
  exports a body unless the definition is in an `abstract` or `opaque`
  block. Idris 2 exports a body only for `public export`. Lean 4 exposes a
  `def` body only with `@[expose]`.
- **Resolution:** In a `-XDependentTypes` module with an export list, the
  item `f` exports the name and the type of `f`. The item `f (..)` also
  exports the body. A module without an export list exports all bodies,
  because Haskell exports all names in that case. A module without
  `-XDependentTypes` exports all bodies (the Opt-In Principle).
- **Reason:** The thesis rule, Idris 2 and Lean 4 agree. The rule without
  an export list follows the Haskell convention, like a Lean 4
  `@[expose] public section`.
- **Status:** Implemented. See `Note [Exporting function bodies]` in
  `GHC.Tc.Gen.SourceTable`.

### B2. Import lists and bodies

- **Sources:** The thesis rule names "import/export list", so an import
  list can also remove a body. Idris 2 and Lean 4 control bodies only at
  the definition site. Lean 4 has `import all`, which adds bodies and never
  removes them.
- **Resolution:** An import list cannot remove a body that the defining
  module exports: one interface serves all importers, as in Idris 2 and
  Lean 4. The thesis import rule is a warning, `-Wmissing-body-imports`
  (GHC-52962), on by default. It fires when a `-XDependentTypes` module
  imports `f` by an import item without `(..)` and a type that the module
  writes uses the body of `f`: a call reduces by the equations of `f`, or a
  closed call runs the code of `f`. `-Werror=missing-body-imports` gives
  the accept and reject behaviour of the thesis.
- **Reason:** The thesis rule becomes a warning, and the semantics are as
  in Idris 2 and Lean 4. So `import Prelude ((.))` keeps working: `(.)`
  still reduces in types.
- **Status:** Implemented. See `Note [Exporting function bodies]` in
  `GHC.Tc.Gen.SourceTable`.
- **Scope for improvement:** Strict narrowing, where an import item `f`
  hides the body of `f`. It needs a per-module gate on family reduction
  and changes to user-facing output. Measured cost: +2.0% allocation on a
  43-module book corpus, +0.2% on dependent-base, and +0.15% on parsec.

### B3. An exported body that uses a hidden name

- **Sources:** The thesis does not discuss this case. Idris 2: "`public
  export` definitions cannot use `private` or `export` names". Lean 4: "No
  information from the private scope can be used in the public scope".
- **Resolution:** `f (..)` exports the implementation of `f` with the
  functions that it uses. So a function that the module does not export
  keeps its body, and an exported body can call it. A new warning,
  `-Wexported-body-uses-withheld` (GHC-52961), is on by default. It fires
  in a `-XDependentTypes` module with an export list when a published body
  uses a function `g` whose body is withheld: a local `g` that the export
  list exports only as `g`, or an imported `g` whose defining module
  withholds its body. A published body is the body of an item `f (..)`, of
  a function that the module does not export, or of an instance method.
  Importers cannot reduce a call of `f` past `g`. The warning is at the
  definition that uses `g`.
- **Reason:** The resolution follows the thesis: `f (..)` "also includes
  pred's implementation", and the functions that the implementation uses
  are part of it. Where Idris 2 and Lean 4 reject the definition, GHC
  warns.
- **Status:** Implemented. See `withheldBodyUses` and
  `Note [Exporting function bodies]` in `GHC.Tc.Gen.SourceTable`.
- **Scope for improvement:** `-Werror=exported-body-uses-withheld` gives
  the Idris 2 rule. GHC could publish only the bodies of the unexported
  functions that a published body reaches. That makes interfaces smaller
  and avoids some recompilation. The roots of that reachability must
  include instance methods, associated type instances, and the types of
  exported things.

### B4. Instance methods

- **Sources:** The thesis does not discuss this case. Haskell exports all
  instances. Lean 4 always exposes the body of an `instance`, and a single
  field can be marked `private`. The Idris 2 documentation does not discuss
  the visibility of implementations.
- **Resolution:** GHC publishes the body of an instance method as it
  publishes the body of an item `f (..)`, as Lean 4 does. The warning of B3
  also covers a method body that uses a function whose body is withheld,
  and the functions that only types use.
- **Reason:** Haskell has no syntax to hide one method of an instance.
- **Status:** Implemented.

### B5. Computation with a body that is not exported

- **Sources:** The thesis: "hiding the implementation of pred would
  prevent an importing module from writing safeTail". Idris 2 uses an
  `export` definition only by its type. Lean 4: a constant without an
  exposed body "cannot be unfolded".
- **Resolution:** An importer treats a call of `f` as a stuck type when the
  body of `f` is not exported. GHC also does not run the compiled code of
  `f` to evaluate a closed call.
- **Reason:** Without this, a closed call such as `f 4` still reveals the
  body of `f`.
- **Status:** Implemented. An open call is stuck. The interface marks a
  function without equations whose body is withheld with `WithheldBodyId`,
  and GHC refuses to run its compiled code in a closed call. See
  `Note [Exporting function bodies]` in `GHC.Tc.Gen.SourceTable`.

### B6. Bodies of functions from modules without `DependentTypes`

- **Sources:** The Opt-In Principle of Proposal #378: "Users who do not opt
  into dependent types will not be affected by them." The thesis, §4.4.6:
  writing `pred(..)` in an export list "also includes pred's
  implementation".
- **Resolution:** A module without `-XDependentTypes` writes no source
  tables into its interface, unless `-fwrite-source-equations` is given.
  A `-XDependentTypes` module that uses an imported function `f` in a type
  builds the table of `f` from the unfolding of `f` in the interface of the
  defining module, and keeps it for the session. For a module of another
  unit, the Core can also come from the simplified Core of the module
  (`-fwrite-if-simplified-core`); GHC builds the boot libraries with this
  flag, so their interfaces give the Core of every function, also of
  recursive functions such as `map`. For a module of the same unit, only
  the unfolding counts, because only the unfolding is in its ABI hash.
  If no Core of `f` is available, calls of `f` in types stay stuck. Every
  importer builds the table from the Core of the defining module, so a
  re-export `f (..)` needs no table of its own: with the reading that
  `pred(..)` "also includes pred's implementation", the implementation is
  the Core in the interface of the defining module.
- **Reason:** The interface of a module without `-XDependentTypes` is the
  stock interface, so a change to a function body at -O0 does not recompile
  the importers. Unfoldings are part of the interface hash, so a change to
  the body of `f` at -O1 recompiles the importers that use its table.
- **Status:** Implemented for function case tables and imported instance
  method tables (for example `fmap`, `bimap`, and `foldr`), and the
  three-module Hadrian `-fwrite-source-equations` bridge is removed. Open: a
  package that is rebuilt in place under the same unit id, after a body
  change that keeps the ABI hash, can leave stale tables in its importers.
  See `Note [Source tables of imported functions]` in
  `GHC.Tc.Gen.ImportedTable`. This entry replaces the earlier reading of the
  Opt-In Principle, "modules without `-XDependentTypes` publish their tables
  as before".

### B7. The `Fun` pattern in `Type.Reflection` and arrow matchability

- **Sources:** GHC Proposal #242 separates unmatchable term function arrows
  (`U`, written `a -> b`) from matchable constructor kind arrows (`M`,
  written `a %M -> b`), but does not specify the signature or matching
  behavior of `Type.Reflection.Fun`. The Opt-In Principle of Proposal #378
  requires existing code without `-XDependentTypes` to keep working.
- **Resolution:** `Fun` keeps its stock `base` signature and contract: it
  matches only unrestricted unmatchable (`U`) function arrows and provides
  `fun ~~ (arg -> res)`. Its builder `Fun arg res` constructs a `U`/`Many`
  arrow directly. The `Fun'` pattern matches an unrestricted arrow of any
  matchability and exposes the `TypeRep` of the matchability parameter `ma`.
  Code that inspects constructor kind arrows (`M`) or arrows of arbitrary
  matchability uses `Fun'` (for example `Data.Typeable.funResultTy` and test
  `T19288`). See `R1` and `Note [Matchability in reflection]` in
  `GHC.Internal.Data.Typeable.Internal`.
- **Reason:** Two designs were considered:
  1. Broad `Fun` (existential `ma` with `fun ~~ FUN @ma 'Many arg res` and
     `Typeable ma`): preserves kind inspection with `Fun`, but breaks stock
     Haskell code that matches `Fun arg res` to apply a function (`f x`) and
     breaks unannotated `Fun arg res` builder expressions at compile time.
  2. Narrow `Fun` (`U` only, plus `Fun'` for arbitrary `ma`): preserves stock
     `base` compatibility for dynamic function application (`dynApply`,
     `Fun arg res -> f x`) and unannotated `Fun` builders, matches the
     symmetry of `App`/`App'` and `LinearTypes` (where `Fun` matches only
     `Many` arrows), and lets GHC warn via `-Woverlapping-patterns` when a
     static `M` arrow is matched against `Fun`. Only polymorphic kind
     inspection code needs `Fun'`.
- **Status:** Implemented. See `R1`.

## C. Constructor telescopes

### C1. An equality after a retained field

- **Sources:** The thesis, §3.1, has constructors with "an equality
  constraint after a runtime argument", for example
  `Stepped :: Π (e' :: Expr '[] ty) → ('eval e ∼ 'eval e') ⇒ StepResult e`,
  and says that "generalizing this form poses no real difficulty". In Pico
  (thesis, §5), "later binders may depend on earlier ones". In the core
  language of the ICFP 2017 paper, a coercion abstraction can occur under a
  relevant abstraction. Proposal #378 does not discuss this case. Proposal
  #402 permits "a free order of quantifiers".
- **Resolution:** A constructor with a `foreach` field can have contexts
  of `(~)`, `(~~)`, and ordinary class constraints after its fields, also
  between fields, and combined with a prefix context or a prefix existential
  type variable. The constraints can mention the earlier fields and prefix
  type variables. The worker binds any prefix existentials and prefix
  dictionaries before the fields, takes each post-field coercion or class
  dictionary at its position in the telescope, and a match brings each group
  in as Givens at its position.
- **Reason:** A post-field constraint can mention a field, so its evidence
  must come after that field. Coercions have no runtime representation; class
  dictionaries are ordinary lazy dictionary fields.
- **Status:** Implemented, together with an existential `forall` after a
  field (Pico's type binders in the telescope; its kind can mention the
  earlier fields). The binder can also be required (`forall b ->`), as
  before the fields: `MkW n Int x` builds a value and `MkW n b x` matches
  one. A type pattern binds an invisible binder at its position, as for an
  ordinary constructor: `MkIx n @t q`, also with a kind signature that
  mentions a field: `MkIx n @(t :: Tag n) q`. Passing a constructed index
  such as `S Z` to a field whose later type binder has a kind that mentions
  it works through CorePrep at `-O0` and `-O2` (tests `DependentConTeleC1Run`
  and `DependentConTeleC1RunO2`). Retained constructors also support
  multi-index GADT branches and in-scope retained indices in kind signatures.
  Their ordinary fields support `!`, `UNPACK`, and
  `-funbox-small-strict-fields` (`UnpackRetainedCon`). With `-XStrictData`
  and `-funbox-strict-fields`, an independent retained witness can unpack
  in an optimised positional constructor. `UnpackRetainedWitness` checks
  the heap layout and calls a dependent function with the rebuilt witness in
  an imported pattern match. It also checks that a witness used in a later
  field's type stays boxed and that the flags preserve strictness. Retained
  record witnesses and constructors with result equalities or post-field
  telescopes keep their retained fields boxed. Bangs on a `foreach` binder
  domain remain unsupported. A late type variable can index the
  result when the result equality preserves the index's kind. `LateConstructorResult`
  checks required and invisible binders in separate modules at `-O0`
  and `-O2`. `LateConstructorResultKindFail` checks a refinement that
  would change the index's kind.
  `HasochismOrderedMerge` uses the ordering dictionaries from both
  branches of the paper's generic merge. [Hasochism, §4](https://personal.cis.strath.ac.uk/conor.mcbride/pub/hasochism.pdf#page=5)

  Post-field contexts reject implicit parameters and non-class constraint
  variables (test `RetainedFieldTelePredFail`). Template Haskell reifies these
  constructors in the form of a quote of the same declaration; a strict or
  unpacked field after a
  telescope binder is not reified yet.

  [Proposal #378 §4.4](https://ghc-proposals.readthedocs.io/en/latest/proposals/0378-dependent-type-design.html#quantifiers)
  defines retained quantification. [Proposal #402](https://ghc-proposals.readthedocs.io/en/latest/proposals/0402-gadt-syntax.html#proposed-non-terminals)
  specifies strictness and unpack pragmas for constructor arrow and record
  field types. The fork checks `foreach (x :: t)` with
  `tcRetainedBinderDomain`. An annotation such as `!t` or
  `{-# UNPACK #-} !t` in that domain gives `GHC-18932`.
  The worker keeps one boxed slot for each retained Id. In a case alternative
  this slot binds the Id before later binder kinds can refer to it.
  Reconstructing the value in the alternative body would put the Id outside
  their scope. See `Note [Unpacked ordinary fields in retained constructors]`
  in `GHC.Core.DataCon`.

### C2. A result index computed from a retained field

- **Sources:** The thesis, Proposal #378 and the ICFP 2017 paper do not
  discuss this case. Stock GHC accepts the singleton form
  `SNat z -> Cmp m (Plus m (S z))`.
- **Resolution:** A result argument can be any type that mentions the
  retained fields, for example `Cmp m (plus m (S z))`. GHC makes a fresh
  parameter and the equality `n ~ plus m (S z)`, as for an ordinary GADT.
- **Reason:** This gives parity with stock GHC. A match gives the equality
  but does not determine the field from the index.
- **Status:** Implemented.

### C3. Promotion of a constructor with a post-field telescope

- **Resolution:** GHC promotes retained constructors with post-field type
  or nominal equality binders (`dcTeleBndrs`) and retained constructors with
  a result equality (`dcEqSpec`). Each post-field equality becomes an
  inferred `CoVar` binder with `Phantom` role in the promoted constructor's
  kind; type-level applications solve a Wanted nominal equality, and
  type-family patterns bind a fresh pattern `CoVar`. GHC Proposal #547
  disallows promotion of constructors with written constraints, including
  equalities. `DependentTypes` permits the post-field nominal equalities
  described here. Promotion still rejects prefix contexts and post-field
  class constraints.
- **Status:** Implemented. See L1 and `Note [Promoting constructor
  telescopes with equalities]` in `GHC.Core.DataCon`.

### C4. Dependent record projections and multi-constructor dependent sums

- **Sources:** GHC Proposal #282 (`OverloadedRecordDot`), Proposal #583
  (`HasField`), and the dependent sums card of the roadmap.
- **Resolution:** Dependent record sums support single dot projections
  (`r.letters`), `let`-bound dot receivers without type signatures
  (`let i = b.inner in vlen i.letters`), nested dot projections
  (`b.inner.letters`), and multi-constructor records that share dependent
  fields and record updates.
- **Boundaries:**
  - `let`-bound dot receivers must be non-cyclic.
  - Custom user `HasField` instances keep precedence over dependent selector
    rewriting.
  - `UNPACK` pragmas and `-funbox-small-strict-fields` work on ordinary
    strict fields of both positional retained constructors and dependent
    records. This includes a primitive nominal coercion for `(:~:)` and the
    `Coercible` dictionary for `Coercion` (`UnpackRetainedCon`,
    `UnpackRetainedRecord`, `UnpackEqRetained`). An ordinary product
    payload can refer to an earlier retained field. For example,
    `CountedPayload n` can store an `Int#` in the worker at `-O2`. The
    pattern match substitutes the earlier retained binder into the unpacked
    field types, including `Field b` in `Payload (Field b) Int`
    (`UnpackRetainedCon`). A positional constructor can also unpack a
    newtype payload indexed by an earlier retained field before a later
    `forall` and equality. A payload after that `forall` can use its
    type variable. Interface decoding uses the bindings in scope at the
    source field. The unpacked fields preserve the original retained
    witness's laziness (`UnpackRetainedTelescope`).
- **Status:** Implemented (tests `RoadmapDependentSums`,
  `RoadmapDependentSumsBrokenLetDot`, `RoadmapDependentSumsBrokenNestedDot`,
  and `RoadmapDependentSumsBrokenMultiCon`).

### C5. Promotion of a data family instance constructor

- **Resolution:** The promoted constructor has the public family application
  as its result kind. This supports poly-kinded instances, unlifted instances,
  and representation-polymorphic newtypes. A retained instance constructor
  can have an existential binder, an erased binder or nominal equality after
  a field, or a GADT result refinement. The constructor must satisfy the
  runtime checks for retained fields.
- **Reason:** The worker returns the representation type. The wrapper casts
  that result to the family application at the refined arguments. The
  interface stores the existing constructor telescope and result equalities.
- **Boundary:** Proposal #547 disallows promotion of constructors with
  written constraints. The `DependentTypes` exception for post-field nominal
  equalities also applies to data family constructors. Written class
  constraints and prefix contexts remain unpromotable. The promoted
  positional telescope requires lazy fields. The runtime constructor can
  still unpack a strict indexed product before or after a post-field
  binder. `NativeRetainedFamilyField` checks both runtime layouts and
  promotes a constructor with the same telescope and a lazy payload.
- **Status:** Implemented. See `NativeDataFamilyPrimitiveFields`,
  `NativeRetainedFamilyField`, `NativeRetainedFamilyResult`,
  `NativeRetainedFamilyBadEquality`, and `NativeRetainedFamilyClassPromotion`.

## E. Extensions

### E1. `DependentTypes` and list and tuple puns

- **Sources:** #378 is silent on whether `-XDependentTypes` implies
  `NoListTuplePuns` (GHC Proposal #475). It says only that "DH programmers
  may find it convenient to avoid punning".
- **Resolution:** `-XDependentTypes` does not imply `NoListTuplePuns`. A
  module that writes lists or tuples as values in types enables
  `NoListTuplePuns` itself, or uses the promoted forms `'[x, y]` and
  `'(x, y)`.
- **Reason:** Consistency and least surprise. No other implied extension
  changes how existing code parses, and a user who adds `DependentTypes` to
  the extensions of a package keeps a working `main :: IO ()`.
- **Status:** Implemented.

### E2. Deprecation of `-XCUSKs`

- **Sources:** Accepted GHC Proposal #54 (`StandaloneKindSignatures`) and
  Proposal #425.
- **Resolution:** Enabling `-XCUSKs` emits a deprecation warning that points
  to `-XStandaloneKindSignatures`. `-XNoCUSKs` stays silent. `-Wcusks` is
  part of `-Wcompat` and suggests the standalone kind signature to write.
- **Boundary:** This is deprecation by warning only, not removal.
  `Haskell98` and `Haskell2010` keep `CUSKs` on for backward compatibility,
  while `GHC2021`, `GHC2024`, and `DependentTypes` keep `CUSKs` off.
- **Status:** Implemented (tests `CuskWarning`, `CuskWarningCompat`,
  `RoadmapDeprecateCusksFlag`, and `RoadmapDeprecateNoCusksFlag`).

### E3. Syntactic unification and index unification boundaries

- **Sources:** GHC Proposal #378 (§4.3 and §4.7), Proposal #281, upstream
  issue #24159, and upstream issue #25121.
- **Resolution:** Surface term syntax accepts `Int -> Bool`, `foreach`, and
  `∏` as type arguments, and structural unification works across retained
  indices, promoted constructors, and opaque `TermVarTy` constants
  (including imported 0-ary constants).
  For nominal wanted equalities, GHC can solve an unmatchable function
  metavariable applied to distinct, locally bound variables. It checks
  scope and occurrence before using an existing function or building a
  closed type family for the result. It can also contract a forwarding
  lambda with a captured function, such as `\a b -> f a b`. The body must
  apply the capture directly to all remaining binders in order. The
  capture must have the same kind as the lambda.
- **Boundaries:**
  - `exists` and `some` remain ordinary identifiers in term syntax (so
    `Control.Applicative.some` keeps working) and require the `type` herald
    there.
  - A type written outside an argument position (such as `f x = Int -> Int`)
    remains a parse error per upstream grammar design (#24159), and `HsExpr`
    and `HsType` remain separate internal ASTs (#25121). Both are deferred to
    upstream GHC merges to avoid ecosystem and merge-conflict breakage (see L9).
  - The solver leaves repeated and non-variable pattern arguments
    unresolved by the Miller step. It has no general flex–flex procedure
    for different metavariable applications. Call reduction uses the
    open-term and closed-term evaluators.
- **Status:** Partial. See `NativeDependentCompose`,
  `NativeMillerCapturedEta`, `NativeMillerCapturedEtaOrder`, and
  `NativeMillerInvalidPatterns`.

### E4. Promoted unboxed-sum arm syntax

- **Sources:** GHC Proposals #378 and #475 do not specify a selected-arm
  spelling in types.
- **Resolution:** With `DependentTypes` and `UnboxedSums`, use the
  expression spelling `(# x | #)` or `(# | y #)` in types. The arity is
  one more than the number of bars. The position of the payload gives the arm.
  The renamer builds an application of the corresponding promoted
  built-in constructor. This uses the existing interface representation.
- **Coverage:** `NativePromotedUnboxedSumIface` checks source and Template
  Haskell constructors through an interface. The extension-off control
  accepts the ordinary sum type `(# a | b #)` and term injections.

### E5. Logical equality and dependent binders

**Sources.** The [LogicalEquality proposal](specs/logical-equality.rst) gives
the language and library specifications. Liu and Weirich distinguish
logical arguments from programmatic
arguments in [System DE](https://doi.org/10.1145/3607852). Proposal #378
describes dependent types. It leaves equality reflection open.

**Resolution.** Enable `LogicalEquality` to write a termination mode or to
call `GHC.TerminationMode.reflectEq`. The extension implies `Modifiers`.
An ordinary arrow such as `Bool %L -> Bool` can use this extension alone.
A retained binder such as `foreach (t %L :: Tree Bool) -> ...` needs
`DependentTypes` as well. Each extension can be enabled independently.
An unannotated binder remains programmatic. The checker can establish
logical arguments from finite constructors at the call site.

**Reason.** A logical binder constrains its caller. The result can still
diverge. An interface records the mode, and each client must satisfy it,
including clients with both extensions disabled. A source `case` on a
boxed equality keeps its normal evaluation behavior. Only an explicit
`reflectEq` can request checked reflection. The native producer also
requires `-fchecked-native-nat-transport`.

**Status.** Experimental. System DE is the target calculus. The proposal
lists the remaining logical judgments and the evidence required to use a
verified logical result in the totality checker. See the [typing rules and supported fragment](SYSTEM-DE-MODALITY.md).

## T. Termination of functions in types

GHC uses the equations of a function in types only when its certifier accepts
the function. That includes a proof that the recursion terminates. This
section records what GHC does without such a proof, and how a user can assert
termination.

### T1. A function without a termination proof

- **Sources:** GHC Proposal #378 (section "Term variables in types") makes a
  term in a type a skolem that is "equal only to itself", and it has no
  termination requirement for such terms. Eisenberg's thesis (section 4.4.7)
  accepts that type checking is undecidable and relies on the reduction-depth
  limit. Lean 4 accepts a `partial def` but does not unfold it in types. Agda
  rejects a definition that its termination checker does not accept, unless the
  user asserts termination.
- **Resolution:** a function that size-change termination cannot prove keeps
  its runtime meaning and stays opaque in types. A call of it in a type is equal
  only to itself, as for a `partial def` in Lean 4. GHC does not reject the
  function.
- **Reason:** this rule satisfies #378 and needs no user action. Opaque calls
  add no equalities, so the rule is sound. See Note [Fallback for uncertified
  local source functions] in `GHC.Tc.Gen.SourceTable`.
- **Status:** implemented, and it is the default.

### T2. The `TERMINATING` pragma

- **Sources:** the thesis (section 4.4.7): "GHC counts reduction steps and halts
  with an error message if the count gets too high". Agda's
  `{-# TERMINATING #-}` pragma asserts that a definition terminates and skips
  the termination checker.
- **Resolution:** under `-XDependentTypes`, `{-# TERMINATING f #-}` on a
  top-level function `f` makes GHC publish the equations of `f` without the
  size-change check. Reduction in types then relies on `-freduction-depth`. A
  false assertion stops with a reduction stack overflow, and GHC does not hang.
  All other checks of the certifier still apply. For a mutual group, every
  member needs the pragma.
- **Soundness:** consistency does not depend on termination. The rows of a
  table come from complete constructor splits, so they are pairwise apart, as
  the instances of an open type family are. In `GHC.Tc.Gen.SourceTable`,
  `expandCaseDefaults` expands a `DEFAULT` branch into the missing constructors
  and `completeCase` requires all of them. In `GHC.Tc.Gen.SourceClosure`,
  `descendTree` gives a row for each constructor or refutes it.
  - **Retained arguments:** an asserted function has checked equations, so a
    retained argument accepts a call of it (test `TerminatingNominal`).
  - **Safe Haskell:** the pragma is allowed, as `UndecidableInstances` is. A
    false assertion can make type checking fail, but it cannot make it unsound.
  - **Totality:** the advisory totality report classifies an asserted function
    (when it has no other totality failure) and its callers as
    `total assuming TERMINATING`, listing the assumed functions transitively.
    `-Wnon-total-bindings` and `-Wnon-total` accept these bindings, while the
    standalone audit flag `-Wterminating-pragmas` warns on each use so
    `-Werror=terminating-pragmas` enforces the pragma-free subset. Per-binding
    `{-# TOTAL f #-}` requires verified totality without `TERMINATING`
    assumptions, and `{-# PARTIAL f #-}` suppresses `-Wnon-total-bindings` on
    `f` while keeping `f` uncertified for type-level reduction and callers.
  - **Without `-XDependentTypes`:** the lexer does not know the pragma, as in
    stock GHC. GHC warns under `-Wunrecognised-pragmas` and ignores it.
- **Status:** implemented in both certifiers. See Note [The TERMINATING pragma] in
  `GHC.Tc.Gen.SourceTable` and Note [The TERMINATING pragma in the closure certifier] in
  `GHC.Tc.Gen.SourceClosure`. For scope-indexed data, an asserted function can call itself with
  any argument, and the body of a case on a recursive result can call it again, as the thesis
  evaluator does (`eval (App e1 e2) = case eval e1 of LamVal b -> eval (subst e2 b)`).
  - The three clauses of the thesis typed-STLC `step` type-check (test `TerminatingStlcEval`): the
    value, the step inside the function, and the beta step as an equality.
  - Scope for improvement:
    - The full `step` still fails in its beta clause: GHC rejects the retained argument
      `substE LZ e2 body` (GHC-83605). A certified call of a cast GADT field alone is accepted,
      so the cast alone is not the cause. With `let e' = ...`, the solver does not refine
      `$case:eval v e2` through the dependent case on the retained `v`. Both are outside the
      certifier.
    - A mutual `eval`/`apply` pair is not supported in the closure certifier. Inline `apply` instead.

### T3. Erasing a structural induction proof

**Question.** How can a library export a theorem at an index that has no
runtime representation? Its retained proof can inspect the index. Its erased
client cannot.

**Resolution.** The experimental native producer checks the retained source
clauses and their recursive calls. For a branching datatype, it also asks
Core Lint to check the equality at every constructor. Each immediate
recursive field has its own induction hypothesis. The checker verifies the
role, endpoints, and scope of each branch coercion. An auxiliary theorem
can supply an equality after its own branches pass and its arguments are
proved finite. This permits arithmetic lemmas at the sizes of subtrees.

The producer consumes this evidence before it emits a boxed `Refl`.
A separately compiled client can demand the witness and use the equality.
The branch proof uses ordinary nominal coercions scoped to the check.
The interface contains the logical signature.

**Scope.** The erased index must have a closed structural kind. For example,
the library functions can operate on `Tree a`, and the exported theorem can
quantify over an unknown `t` of kind `Tree Bool`. Finite operands can use
closed family equations that cover all constructors and recurse on direct
children. The check rejects partial families and cycles.

[Tree definitions](../../testsuite/tests/ghc-api/nat_induction/InductionTree.hs) ·
[Size theorem](../../testsuite/tests/ghc-api/nat_induction/TreeMirrorSize.hs) ·
[Core Lint rules](../../compiler/GHC/Core/Lint/Induction.hs)

## R. Runtime reflection

### R1. The `Fun` pattern and matchability

- **Difference:** `Fun` in `Type.Reflection` matches only unrestricted
  unmatchable (`U`) function arrows (`fun ~~ (arg -> res)`). It does not
  match constructor kind arrows, which have matchability `M`. `Fun'` matches
  an unrestricted arrow of any matchability and exposes `TypeRep ma`.
- **Reason:** Keeping `Fun` at its stock `U`/`Many` signature preserves
  compatibility for dynamic function application and unannotated `Fun`
  builders, symmetric with `App`/`App'` and `LinearTypes`. Code that inspects
  constructor kind arrows (such as `Data.Typeable.funResultTy` and test
  `T19288`) uses `Fun'`. See `B7` and `Note [Matchability in reflection]` in
  `GHC.Internal.Data.Typeable.Internal`.
- **Status:** Implemented.

### R2. The module of a primitive type constructor

- **Difference:** The `TyCon` of a primitive type, such as `Int64#` or
  `TYPE`, gives the module `GHC.Internal.Prim`. GHC without Dependent
  Haskell gives `GHC.Internal.Types` (test T22510).
- **Reason:** `GHC.Internal.Prim` defines these types, and their
  fingerprints use it. If the stored module differs, the fingerprint
  changes when the `TyCon` is read back from a binary representation. See
  Note [Primitive Typeable module identity] in `GHC.Tc.Instance.Typeable`.
- **Status:** Implemented.

## M. Matchability and coercion

### M1. Coercion between matchable and unmatchable function types

- **Difference:** `Data.Coerce.coerce` rejects coercing an unmatchable
  function type (`U`) to a matchable one (`M`), even when the binder
  visibility differs only between invisible `forall t.` and visible
  `forall k ->`. Test `CoerceToVDQ` fails with `GHC-18872` for this reason.
- **Reason:** Under GHC Proposal #242, matchability equality in `ForAllCo`
  and `FunCo` is nominal, also at `Representational` role (like
  multiplicity). In `CoerceToVDQ`, `data family S0Inhabitant` fixes its kind
  `S0` to `forall (k :: Type) -> @M (k %M -> k)`, whereas `forall t. t -> t`
  is `forall t. @U (t %U -> t)`. Solving `Coercible` requires `U ~N M`,
  which is false. Coercion to a visible `forall k ->` still works when both
  sides share `@U` (see `CoerceToVDQUnmatchable`).
- **Status:** Implemented.

## P. Plugins

### P1. Type-evaluation plugins

- **Scope:** Extension beyond GHC Proposal #378 and the Serokell Dependent
  Haskell roadmap. See also `X2`.

Under `DependentTypes`, `typeEvalPlugin` can offer a reduction for a
saturated type family application after the existing reducers stop.
The solver tries the returned type with its reduction budget. A
reflexive step leaves the expression unchanged.

GHC checks the nominal role, endpoints, kind, and scope of the returned
proof and type. The proof must be complete and retain its derivation.
A named `PluginProv` records a trusted assertion. The plugin author
must establish that equality.

The hook state belongs to one module typechecking session. While hooks
are active, the solver preserves plugin evidence when a hook accepts
and keeps coercion zapping for native reductions when no hook accepts.
The family-reduction cache stays active for ground reductions that do
not visit a stuck family application, so hook callbacks remain visible
on stuck arguments. Recompilation tracks the resolved loaded plugin
modules and their effective options in order.

`TypeEvalPluginCase` uses a plugin inside a type-level case and asks
the checker to validate a declared nominal family axiom. It also checks
the reduction limit, per-module options, recompilation, and cleanup.
See `Note [Type-evaluation plugins]` in `GHC.Tc.Gen.OpenTypeEval` and
`Note [Validating type-evaluation plugin evidence]` in `GHC.Core.Lint`.

### P2. Totality-checking plugins

- **Scope:** Extension beyond GHC Proposal #378 and the Serokell Dependent
  Haskell roadmap. See also `X3` and `X4`.

`Plugin.totalityCheckPlugin` (`GHC.Driver.Plugins`) installs a fallback
hook (`TotalityCheckPlugin`, `TotalityCheckCtx`, `TotalityBinding`,
`TotalityPluginResult`) for strongly connected components (SCCs) that
GHC's built-in totality checker classifies as `UnknownTotality`.

GHC classifies every top-level SCC into four verdicts (`TotalityVerdict`,
serialized in `.hi` files under `hiVersion 84`):
- `VerdictTotal CoreTotalityProv` (`total`): verified by GHC's built-in
  coverage, positivity, and size-change checks.
- `VerdictTotal (PluginTotalityProv ps)` (`total (plugin [p1, ...])`):
  certified directly or transitively by one or more totality-checking
  plugins, parallel to `UnivCo (PluginProv str)`.
- `VerdictTotalAssuming ns` (`total assuming TERMINATING (...)`): relies
  on explicit `TERMINATING` pragmas.
- `VerdictNotTotal k culprit` (`not total (...)`): definitely partial
  (explicit `PARTIAL` pragma, unconditional bottom, or refuted by a
  plugin via `TotalityPluginNotTotal`).
- `VerdictUnknown k culprit` (`unknown (...)`): could not be verified
  (SCT `no-decrease`, missing cases, branch-local bottom, unchecked
  import, FFI, or plugin returned `TotalityPluginUnknown`).

Dispatch is strictly fallback-only: plugins never run on SCCs that GHC
already classified as `Total`, `TotalAssuming`, or `NotTotal`. Installed
plugins run in order until one returns `TotalityPluginTotal prov` (with a
non-empty trimmed provenance label) or `TotalityPluginNotTotal prov doc`
(which stops the plugin chain). Empty provenance strings are ignored so a
plugin cannot forge `CoreTotalityProv`. Plugin provenance propagates
transitively across local and cross-module callers, satisfies
`{-# TOTAL f #-}`, suppresses `-Wnon-total-bindings`, and permits
`-ferase-total-proofs` erasure while preserving any upstream
`TERMINATING` assumptions. Recompilation tracks active
`totalityCheckPlugin` modules and their ordered options. Each plugin's
`totalityPluginInit` and `totalityPluginStop` run inside `bracket`.
See `Note [Totality-checking plugins]` in `GHC.Tc.Gen.Totality`.

## X. Extensions beyond Proposal #378

These features extend this compiler beyond GHC Proposal #378 and the
Serokell Dependent Haskell roadmap. They follow the Opt-In Principle:
modules that do not enable `-XDependentTypes` or the relevant flags and
plugins are unaffected.

### X1. Extended typed holes and expression hole-fit plugins

- **Scope:** Extension beyond Proposal #378 and stock GHC typed holes.
- **What it adds:**
  - `HoleFit` in `GHC.Tc.Errors.Hole.FitTypes` adds `ExprHoleFit`, which
    carries a renamed compound expression (`ehfExpr :: LHsExpr GhcRn`),
    its zonked type (`ehfType`), sub-hole types (`ehfMatches`), and
    optional documentation (`ehfDoc`).
  - `GHC.Tc.Errors.Hole` exports `tcCheckExprHoleFit` and
    `tcCheckPsExprHoleFit` so hole-fit plugins can speculatively
    typecheck compound expressions (including partial expressions with
    sub-holes) against a `TypedHole` with full `TcGblEnv` rollback and
    multiplicity checking.
  - Built-in hole checking handles `TermVarTy` indices, `foreach`
    binders, and required `forall a ->` binders across arbitrary
    `-frefinement-level-hole-fits` levels and
    `-fabstract-refinement-hole-fits`.
  - `DependentCaseSplitHint` inspects unsolved hole types for stuck
    certified function calls on unsplit local variables and suggests
    pattern-matching on those variables under `Suggested fixes`.
- **Status:** Implemented. See `Note [Checking expression hole fits]` and
  `Note [Dependent hole fits and subgoal splitting]` in
  `GHC.Tc.Errors.Hole`.

### X2. Type-evaluation plugins and uninterpreted family hooks

- **Scope:** Extension beyond Proposal #378.
- **What it adds:**
  - `Plugin.typeEvalPlugin` (`GHC.Driver.Plugins`) installs a
    per-module fallback (`TypeEvalPlugin`, `TypeEvalCtx`,
    `TypeEvalResult`) for stuck saturated type-family applications under
    `-XDependentTypes`. GHC validates nominal role, kind, endpoints,
    scope, completeness, and finite plugin fuel (`GHC.Core.Lint`), and
    tracks resolved plugin modules and ordered options during
    recompilation. See `P1`.
  - When a `tcPlugin` is active under `-XDependentTypes`, uncertified
    open term calls elaborate to deterministic equationless closed
    families (`U:<name>`). A `TcPluginSolver` or `TcPluginRewriter` can
    inspect, rewrite, discharge, or refute constraints over those calls.
- **Status:** Implemented.

### X3. Opt-in totality, strict-positivity, and termination analysis

- **Scope:** Extension beyond Proposal #378, which preserves general
  recursion and does not require totality.
- **What it adds:**
  - Opt-in flags (off by default; not enabled by `-Wall` or
    `-XDependentTypes`): `-Wnon-positive-datatypes` (`GHC-92841`),
    `-Wnon-total-bindings` (`GHC-92842`), `-Wnon-total` (warning group;
    formerly `-Wtotality`), `-Wterminating-pragmas` (`GHC-92843`),
    `-ddump-totality`, and `-fwrite-totality`. `-fwrite-totality`
    records cross-module `TotalityInfo` verdicts in `.hi` interfaces and
    exposes them to `typeEvalPlugin` through `tec_lookup_totality`.
  - Per-binding pragmas under `-XDependentTypes`:
    `{-# TERMINATING f #-}` (see `T2`), `{-# TOTAL f #-}` (compile error
    `GHC-92844` if unverified or transitively `TERMINATING`), and
    `{-# PARTIAL f #-}` (suppresses `-Wnon-total-bindings` on `f` while
    keeping `f` uncertified in types).
  - Analysis runs Stage-0 structural and lexicographic measures followed
    by bounded Lee-Jones-Ben-Amram (POPL 2001) size-change termination
    closure (`GHC.Tc.Gen.SizeChange`, `GHC.Tc.Gen.Totality`).
  - `TotalityVerdict` (`GHC.Types.Totality`, `hiVersion 84`) distinguishes
    `VerdictTotal !TotalityProvenance` (`CoreTotalityProv` or transitive
    `PluginTotalityProv ![String]`), `VerdictTotalAssuming ![Name]`,
    `VerdictNotTotal` (explicit `PARTIAL`, unconditional bottom, or
    plugin refutation), and `VerdictUnknown` (unverified SCT/coverage/
    branch-local failures). `Plugin.totalityCheckPlugin` provides a
    fallback hook for `UnknownTotality` SCCs (see `P2`).
- **Status:** Implemented.

### X4. Verified-total zero-payload proof erasure (`-ferase-total-proofs`)

- **Scope:** Extension beyond Proposal #378.
- **What it adds:** Under `-ferase-total-proofs` (implied by `-O1` and
  `-O2`; disable with `-fno-erase-total-proofs`), `GHC.CoreToStg` erases
  saturated `case` scrutinees that call statically verified
  `VerdictTotal` functions (either `CoreTotalityProv` or
  `PluginTotalityProv`, from `{-# TOTAL f #-}` or `-fwrite-totality`,
  matching the trust model of `UnivCo (PluginProv _)`) returning
  single-constructor, coercion-carrying, zero-payload proof types such as
  `(:~:)`, `(:~~:)`, or `Eq#`. GHC never erases unverified, `NotTotal`,
  `TERMINATING`-assumed, or `unsafeCoerce` proofs. Fast-and-loose
  reasoning (Danielsson, Hughes, Jansson, and Gibbons, POPL 2006)
  justifies identical results on finite defined inputs.
- **Status:** Implemented. See
  `Note [Erasing proven-total zero-payload proofs]` in `GHC.CoreToStg`.

### X5. Equational verification of user `RULES` pragmas

- **Scope:** Extension beyond Proposal #378.
- **What it adds:** At `-O1` and `-O2`, GHC verifies user `RULES`
  pragmas equationally (`GHC.Core.OpenWhnf.openExprEqM`, transitive RHS
  closure, and exhaustive splitting on small finite datatypes) so
  verified user rules coexist with open and closed type-level
  evaluation, while boot-library rules are trusted and unverified
  altering user rules are refused. See `L4` and
  `Note [Equational verification of user rewrite rules]` in
  `GHC.Tc.Gen.SourceTable`.
- **Status:** Implemented.

### X6. Dependent-type diagnostic warnings and IDE information

- **Scope:** Extension beyond Proposal #378.
- **What it adds:** Default-on `-XDependentTypes` warnings
  `-Wimplicit-function-quantification` (`GHC-52963`),
  `-Wmissing-body-imports` (`GHC-52962`, see `B2`), and
  `-Wexported-body-uses-withheld` (`GHC-52961`, see `B3`), together with
  extended `.hie` information (`-fwrite-ide-info`) for retained binder
  visibilities, runtime index references, and opaque call indices.
- **Status:** Implemented.

## L. Known limitations

### L1. Promotion of a constructor with a post-field telescope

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
  (`dcOtherTheta`) or post-field class constraints (`Show a =>`). See C3
  for the exception to Proposal #547 for post-field nominal equalities.
- **Status:** Implemented (tests `DependentPromoteRetainedTele`,
  `DependentPromoteRetainedTeleFail`, and `RetainedFieldEqPromoteFail`).
  See `Note [Promoting constructor telescopes with equalities]` in
  `GHC.Core.DataCon`.

### L2. A function that calls a function without a table

- **Sources:** the thesis (section 3.3.3): "Idris embraces partiality, but then
  refuses to evaluate partial functions during type-checking. Dependent Haskell,
  on the other hand, does not care about totality." GHC Proposal #378 makes a
  call that GHC cannot reduce equal only to itself.
- **Problem:** a function whose equation calls a function without checked
  equations gets no table. A data declaration then sees only the opaque head
  `U:f`, and no equation of `f` reduces, also the equations that do not make the
  call.
- **Intended rule:** `f` gets its table, and the call becomes the opaque head
  `U:g`. The closed evaluator still runs first, and the table is only the
  fallback, so a call that reduces today still reduces.
- **Workaround:** give the helper checked equations, or move the uncovered
  case into a separate function.
- **Status:** Implemented. `GHC.Tc.Gen.SourceTable.uninterpEquationTables`
  publishes checked structural equations directly on the opaque head `U:f`
  (referencing uncertified callees via their opaque `U:g` families) without
  installing a `T:f` table. Closed calls still run `ClosedEval` first, and
  body withholding (`withholdSourceBodies`) strips equations from `U:f` when
  the export list hides the body of `f`.

### L3. A call without checked equations as a retained argument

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
- **Status:** Implemented (tests `RoadmapDependentProductsBroken`,
  `NativeRetainedScrutineeUncertified`, `DependentUninterpEquations`, and
  `DependentUninterpMismatchFail`).

### L4. Prelude functions with rewrite rules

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

### L5. A class method with a dictionary from a constraint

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

### L6. Computation over numeric types and constants in types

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
- **Still open / boundaries:** A specialization at `Natural` or at a user
  `Num` instance stays unreduced. `NegativeLiteral` stores its target kind
  and magnitude. A user instance reduction would also need evidence for
  the selected dictionary and its method result. Equal inputs to the
  same opaque string worker give equal indices. Different inputs require
  separate evidence.
- **Status:** Implemented for closed evaluation, bare and imported 0-ary
  constant unfolding, and dependent-pair calls (tests `NativeClosedCallInt`,
  `NativeListIntLiteral`, `DepPairInType`,
  `RoadmapFunctionPromotionBrokenConstant`,
  `RoadmapFunctionPromotionIntConstant`,
  `RoadmapFunctionPromotionBrokenImportedConstant`,
  `TopLevelConstantTypeMismatch`, `BareTopLevelConstant`,
  `BareTopLevelConstantImported`, `BareTopLevelConstantWithheldFail`,
  `BareTopLevelConstantNonTotalFail`,
  `RoadmapClosedTermEvaluatorBrokenWord`,
  `RoadmapClosedTermEvaluatorBrokenInteger`,
  `RoadmapClosedTermEvaluatorBrokenNumeralFirst`,
  `RoadmapClosedTermEvaluatorBrokenFromIntegral`, and
  `RoadmapPromoteLiteralsBrokenUserNumIf`). The items under **Still open /
  boundaries** remain open.

### L7. Homogeneous equality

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
- **Status:** Implemented (tests `RoadmapHomogeneousEqualityBroken`,
  `HomEqUnliftedKindDeferred`).

### L8. Unlifted kinds and primitive results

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

### L9. Items deferred to upstream GHC or separate work

- **Internal AST unification and non-argument type syntax (`#25121`,
  `#24159`):** Merging `HsExpr` and `HsType` into one AST and allowing
  bare type syntax outside argument positions remain deferred to upstream
  GHC merges to avoid broad ecosystem and merge-conflict breakage (see E3).
- **Invisible `@a` binders in pattern synonyms (`#27642`):** Tracked
  upstream in GHC.
- **Fixed-width sized primitive type literals (`Int8#` through `Word64#`):**
  Still rejected with GHC-51819 (see L8) pending an upstream type
  representation and interface encoding decision.
- **Dependent Core formalization and termination modalities:** The
  mechanized soundness proof in `dependent-haskell-core` covers the core
  fragment; extending mechanization and termination-modality work beyond
  that kernel is tracked separately while Core Lint checks the compiler IR.
