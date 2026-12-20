#!/usr/bin/env bash
# GHC must not publish equations that a rule can change, also when only the
# desugaring of an unrelated binding loads the module of the rule.
# See Note [Desugaring for the final tables] in GHC.Tc.Gen.SourceTable.
# One-shot compilation, because --make shows GHC the rules of all home modules.
set -euo pipefail
ghc=$1
compile() { "$ghc" -package-env - -v0 -O0 -fenable-rewrite-rules -Wunused-do-bind -Wwarn "${flags[@]}" -c "$1.hs" > "$1.log" 2>&1; }

for flags in "" "-DRULE"; do
  flags=($flags)
  rm -f ./*.hi ./*.o
  for m in Function Rule Action Table; do compile "$m" || { cat "$m.log"; exit 1; }; done
  if compile Proof; then result=accepted; else result="refused, $(grep -oE 'GHC-[0-9]+' Proof.log | head -1)"; fi
  echo "flags '${flags[*]}': proof $result"
done
