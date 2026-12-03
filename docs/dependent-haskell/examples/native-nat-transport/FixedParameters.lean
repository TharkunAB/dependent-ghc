namespace FixedParameters

/-- The neutral induction index and its distinct fixed logical parameters. -/
inductive Motive (arity : Nat) where
  | index
  | parameter (p : Fin arity)
  | zero
  | succ (arg : Motive arity)
  | call (left right : Motive arity)
  deriving DecidableEq

/-- Addition recurses on its first argument in the checked family. -/
def plus : Nat → Nat → Nat
  | 0, m => m
  | n + 1, m => (plus n m).succ

/-- A partial interpretation can return a value for every finite pair if it satisfies both equations. -/
structure FamilyEquations (f : Nat → Nat → Option Nat) : Prop where
  zero : ∀ m, f 0 m = some m
  succ : ∀ n m, f n.succ m = (f n m).map Nat.succ

theorem family_total (eqs : FamilyEquations f) (n m : Nat) : f n m = some (plus n m) := by
  induction n with
  | zero => exact eqs.zero m
  | succ n ih => rw [eqs.succ, ih]; rfl

namespace Motive

def eval (ρ : Fin k → Nat) (n : Nat) : Motive k → Nat
  | .index => n
  | .parameter p => ρ p
  | .zero => 0
  | .succ a => (eval ρ n a).succ
  | .call a b => plus (eval ρ n a) (eval ρ n b)

/-- Interpret the source grammar with a possibly partial binary family. -/
def partialEval (f : Nat → Nat → Option Nat) (ρ : Fin k → Nat) (n : Nat) : Motive k → Option Nat
  | .index => some n
  | .parameter p => some (ρ p)
  | .zero => some 0
  | .succ a => (partialEval f ρ n a).map Nat.succ
  | .call a b => do f (← partialEval f ρ n a) (← partialEval f ρ n b)

theorem eval_total (eqs : FamilyEquations f) (ρ : Fin k → Nat) (n : Nat) (t : Motive k) :
    partialEval f ρ n t = some (eval ρ n t) := by
  induction t with
  | index | parameter | zero => rfl
  | succ a ih => simp only [partialEval, ih, Option.map_some, eval]
  | call a b iha ihb =>
    simp only [partialEval, iha, ihb, eval]
    exact family_total eqs _ _

def subst (x : Motive k) : Motive k → Motive k
  | .index => x
  | .parameter p => .parameter p
  | .zero => .zero
  | .succ a => .succ (subst x a)
  | .call a b => .call (subst x a) (subst x b)

theorem eval_subst (ρ : Fin k → Nat) (n : Nat) (x t : Motive k) :
    eval ρ n (subst x t) = eval ρ (eval ρ n x) t := by
  induction t <;> simp_all [eval, subst]

/-- Inspect the original successor and first-argument positions. Return a new reduct as it is. -/
def reduce : Motive k → Motive k
  | .succ a => .succ (reduce a)
  | .call a b => match reduce a with
    | .zero => b
    | .succ p => .succ (.call p b)
    | a' => .call a' b
  | t => t

theorem eval_reduce (ρ : Fin k → Nat) (n : Nat) (t : Motive k) :
    eval ρ n (reduce t) = eval ρ n t := by
  induction t with
  | index | parameter | zero => rfl
  | succ a ih => exact congrArg Nat.succ ih
  | call a b ih _ =>
    change eval ρ n (reduce (.call a b)) = plus (eval ρ n a) (eval ρ n b)
    rw [← ih]
    cases h : reduce a <;> simp only [reduce, h, eval, plus]

def wrap : Nat → Motive k → Motive k
  | 0, t => t
  | d + 1, t => .succ (wrap d t)

theorem eval_wrap {ρ : Fin k → Nat} {n : Nat} {l r : Motive k} (same : eval ρ n l = eval ρ n r)
    (d : Nat) : eval ρ n (wrap d l) = eval ρ n (wrap d r) := by
  induction d with
  | zero => exact same
  | succ _ ih => exact congrArg Nat.succ ih

/-- These equalities express the three comparisons after nominal reduction. -/
structure Premises (l r : Motive k) (d : Nat) : Prop where
  base : reduce (subst .zero l) = reduce (subst .zero r)
  left : reduce (subst (.succ .index) l) = wrap d l
  right : reduce (subst (.succ .index) r) = wrap d r

theorem equality_at_erased_index {l r : Motive k} (h : Premises l r d) (ρ : Fin k → Nat)
    (n : Nat) : eval ρ n l = eval ρ n r := by
  induction n with
  | zero =>
    have base := congrArg (eval ρ 0) h.base
    simpa only [eval_reduce, eval_subst, eval] using base
  | succ n ih =>
    have left := congrArg (eval ρ n) h.left
    have right := congrArg (eval ρ n) h.right
    simp only [eval_reduce, eval_subst, eval] at left right
    exact left.trans ((eval_wrap ih d).trans right.symm)

theorem common_finite_value {l r : Motive k} (eqs : FamilyEquations f) (h : Premises l r d)
    (ρ : Fin k → Nat) (n : Nat) :
    ∃ v, partialEval f ρ n l = some v ∧ partialEval f ρ n r = some v := by
  refine ⟨eval ρ n r, ?_, eval_total eqs ρ n r⟩
  rw [eval_total eqs, equality_at_erased_index h]

abbrev succLeft : Motive 1 := .call .index (.succ (.parameter 0))
abbrev succRight : Motive 1 := .succ (.call .index (.parameter 0))
example : Premises succLeft succRight 1 := ⟨rfl, rfl, rfl⟩

abbrev assocLeft : Motive 2 := .call (.call .index (.parameter 0)) (.parameter 1)
abbrev assocRight : Motive 2 := .call .index (.call (.parameter 0) (.parameter 1))
example : Premises assocLeft assocRight 1 := ⟨rfl, rfl, rfl⟩

example : ¬ Premises succLeft (.succ (.call .index .index)) d := by
  intro h
  cases h.base

#print axioms eval_reduce
#print axioms equality_at_erased_index
#print axioms common_finite_value
#print axioms FixedParameters.family_total

end Motive
end FixedParameters
