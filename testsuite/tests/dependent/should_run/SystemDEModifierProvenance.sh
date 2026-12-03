#!/usr/bin/env bash
set -euo pipefail

compiler=$1
shift
flags=(-v0 -fforce-recomp -package-env - -fdiagnostics-color=never "$@")

"$compiler" "${flags[@]}" -c SystemDEProgrammaticOff.hs
sed '/OPTIONS_GHC/d' SystemDEProgrammaticOff.hs > SystemDEProgrammaticWarn.hs
if "$compiler" "${flags[@]}" -Werror=unrecognised-modifiers -fno-code \
    SystemDEProgrammaticWarn.hs > direct.log 2>&1; then
  echo 'Expected a direct modifier warning promoted to an error' >&2
  exit 1
fi
grep -Fq 'Unrecognised modifier' direct.log

"$compiler" "${flags[@]}" --make -no-link -DLINEAR SystemDEModifierSpliceOff.hs
for mode in LOGICAL PROGRAMMATIC; do
  if "$compiler" "${flags[@]}" --make -no-link "-D$mode" SystemDEModifierSpliceOff.hs > "$mode.log" 2>&1; then
    echo "Expected rejection of the generated $mode modifier" >&2
    exit 1
  fi
  grep -Fq '[GHC-57429]' "$mode.log"
done
grep -Fm1 '[GHC-57429]' LOGICAL.log
