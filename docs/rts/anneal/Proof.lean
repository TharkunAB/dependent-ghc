module
prelude
public import Expected
import Anneal.AiPcc.MirPcc
import Anneal.MirWp.Execution

@[expose] public section

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp

private theorem run (x y : Nat) (value : Bool)
    (hValid : ValidEntryArgs Captured.body_0
      [.scalar ⟨.i32, true, BitVec.ofNat 128 x⟩,
       .scalar ⟨.i32, true, BitVec.ofNat 128 y⟩])
    (hRun : Anneal.MirWp.Runs Captured.body_0 32
      [.scalar ⟨.i32, true, BitVec.ofNat 128 x⟩,
       .scalar ⟨.i32, true, BitVec.ofNat 128 y⟩]
      (.bool value)) :
    Behavior (entryProgForBody Captured.program 0)
      { args := [.scalar ⟨.i32, true, BitVec.ofNat 128 x⟩,
                 .scalar ⟨.i32, true, BitVec.ofNat 128 y⟩] }
      (.returned ⟨.bool value, ⟨[]⟩⟩) := by
  exact behavior_of_returns rfl rfl hValid (run_initial_success hRun).2

public theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · intro id body found
    cases id with
    | zero =>
      have same : Captured.program.bodies[0] = body := Option.some.inj found
      subst body
      exact Anneal.AiPcc.AutoProve.bodyVerified_of_autoVerifyAcyclic rfl rfl rfl
    | succ id => cases found
  · refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
    · apply run 0 1 true
      rfl
      rfl
    · apply run 1 1 false
      rfl
      rfl
    · apply run 0 0 false
      rfl
      rfl
    · apply run 4294967295 1024 false
      rfl
      rfl
    · apply run 1023 1024 true
      rfl
      rfl
    · apply run 1024 1024 false
      rfl
      rfl

end Proof

end
