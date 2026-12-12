module
prelude
public import Trusted.MirSemantics

@[expose] public section

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

def fd (bits : Nat) : Val :=
  .scalar ⟨.i32, true, BitVec.ofNat 128 bits⟩

def result (value : Bool) : TerminalOut :=
  .returned ⟨.bool value, ⟨[]⟩⟩

def specs : Specs :=
  { safety := fun _ _ => True
    property := fun program =>
      Behavior (entryProgForBody program 0)
        { args := [fd 0, fd 1] } (result true) ∧
      Behavior (entryProgForBody program 0)
        { args := [fd 1, fd 1] } (result false) ∧
      Behavior (entryProgForBody program 0)
        { args := [fd 0, fd 0] } (result false) ∧
      Behavior (entryProgForBody program 0)
        { args := [fd 4294967295, fd 1024] } (result false) ∧
      Behavior (entryProgForBody program 0)
        { args := [fd 1023, fd 1024] } (result true) ∧
      Behavior (entryProgForBody program 0)
        { args := [fd 1024, fd 1024] } (result false) }

end Spec

end
