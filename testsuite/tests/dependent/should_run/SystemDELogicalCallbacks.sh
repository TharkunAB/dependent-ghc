#!/usr/bin/env bash
set -euo pipefail

ghc=$1
libdir=$2
root=$PWD
flags=(-B"$libdir" -v0 -fforce-recomp -package-env - -no-user-package-db
       -fdiagnostics-color=never -dcore-lint -dstg-lint -dcmm-lint)
provider=SystemDELogicalCallbacksProvider
client=SystemDELogicalCallbacksClient

reject() {
    local variant=$1 message=$2 status=0
    shift 2
    "$ghc" "${flags[@]}" -i -i../interfaces -fno-code -c -D"$variant" "$@" "$client.hs" >"$variant.log" 2>&1 ||
        status=$?
    if [[ $status != 1 ]] || ! grep -Fq '[GHC-43987]' "$variant.log" ||
       ! grep -Fq "$message" "$variant.log"; then
        cat "$variant.log" >&2
        printf 'Expected GHC-43987 for %s with exit 1, got %s\n' "$variant" "$status" >&2
        return 1
    fi
}

for opt in O0 O2; do
    mkdir -p "$opt"/{provider,client,interfaces}
    (
        cd "$opt/provider"
        cp "$root/$provider.hs" .
        "$ghc" "${flags[@]}" -"$opt" -fomit-interface-pragmas -fno-write-source-equations \
            -hidir ../interfaces -odir ../interfaces -c "$provider.hs"
        "$ghc" -B"$libdir" --show-iface "../interfaces/$provider.hi" >provider.iface
        grep -FA4 '  atZero ::' provider.iface | grep -Fq 'forall (n %L :: Nat).'
        grep -FA5 '  atZero ::' provider.iface | grep -Fq 'WithheldBody'
    )
    (
        cd "$opt/client"
        cp "$root/$client.hs" .
        flags+=(-"$opt")
        "$ghc" "${flags[@]}" -i -i../interfaces -c "$client.hs"
        "$ghc" "${flags[@]}" "$client.o" "../interfaces/$provider.o" -o main
        ./main

        "$ghc" "${flags[@]}" -XImpredicativeTypes -i -i../interfaces -fno-code -c "$client.hs"
        cat > ImportedCallback.hs <<'HS'
{-# LANGUAGE DataKinds, ImpredicativeTypes, NoDependentTypes #-}
module ImportedCallback where

import Data.Proxy (Proxy)
import SystemDELogicalCallbacksProvider (Nat(Z), atZero, callback)

imported :: Maybe (Proxy 'Z)
imported = Just (atZero callback)
HS
        "$ghc" "${flags[@]}" -i -i../interfaces -fno-code -c ImportedCallback.hs

        operand='A logical type argument must be a finite tree'
        context='This context cannot apply an erased logical forall.'
        reject PROGRAMMATIC_OPERAND "$operand"
        reject WILDCARD_OPERAND "$operand"
        reject IMPLICIT_OPERAND 'must be supplied with explicit type application'
        reject PROGRAMMATIC_CALLBACK "$context"
        reject POLYMORPHIC_CALLBACK "$context" -XImpredicativeTypes
        reject DEEP_CALLBACK_TO_P "$context" -XDeepSubsumption
        reject DEEP_CALLBACK_TO_L "$context" -XDeepSubsumption
    )
done
