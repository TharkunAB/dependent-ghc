#!/usr/bin/env bash
set -euo pipefail

ghc=$1
flags=(-B"$2" -v0 -fforce-recomp -package-env - -no-user-package-db
       -fdiagnostics-color=never -dcore-lint -dstg-lint)

reject() {
    local reason=$1 status=0
    shift
    "$@" > diagnostic 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Fq '[GHC-77138]' diagnostic ||
        ! grep -Fq "$reason" diagnostic; then
        cat diagnostic >&2
        return 1
    fi
}

for opt in O0 O2; do
    mkdir -p "$opt"/{iface,provider,client}
    cp LogicalIndexedDecision{Data,Provider}.hs "$opt/provider/"
    cp LogicalIndexedDecisionClient.hs "$opt/client/Main.hs"
    (
        cd "$opt/provider"
        "$ghc" "${flags[@]}" -"$opt" -i -i../iface -odir ../iface -hidir ../iface \
            -c LogicalIndexedDecisionData.hs
        "$ghc" "${flags[@]}" -"$opt" -i -i../iface -odir ../iface -hidir ../iface \
            -c LogicalIndexedDecisionProvider.hs
        "$ghc" -B"$2" --show-iface ../iface/LogicalIndexedDecisionProvider.hi > provider.iface
        awk '
            /^  find ::/ { active = 1 }
            active && /^  LogicalResult: declared premises$/ { found = 1 }
            active && !/^ / { exit }
            END { if (!found) exit 1 }
        ' provider.iface
    )
    (
        cd "$opt/client"
        "$ghc" "${flags[@]}" -"$opt" -i -i../iface -c Main.hs
        "$ghc" "${flags[@]}" Main.o ../iface/LogicalIndexedDecision{Data,Provider}.o -o client
        ./client

        cat > Reject.hs <<'HASKELL'
{-# LANGUAGE CPP, DataKinds, DependentTypes, EmptyCase, ListTuplePuns, Logical #-}

module Reject where

import LogicalIndexedDecisionProvider (Dec (..), Member)

#if defined(INHABITED)
bad :: foreach (t %L :: Bool) -> Dec (Member t '[])
bad _ = No (\_ -> case True of {})
#else
bad :: foreach (t %L :: Bool) (ts %L :: [Bool]) -> Dec (Member t ts)
bad t ts = case ts of
  [] -> No (\ix -> case ix of {})
  _ : _ -> bad t ts
#endif
HASKELL
        reject 'cannot prove that the recursive calls decrease' \
            "$ghc" "${flags[@]}" -"$opt" -i -i../iface -fno-code -c Reject.hs
        reject 'indexed result under its declared premises' \
            "$ghc" "${flags[@]}" -"$opt" -i -i../iface -fno-code -DINHABITED -c Reject.hs
    )
done
