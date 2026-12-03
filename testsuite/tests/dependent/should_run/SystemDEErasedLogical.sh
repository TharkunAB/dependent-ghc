#!/usr/bin/env bash
set -euo pipefail

ghc=$1
libdir=$2
root=$PWD
flags=(-B"$libdir" -v0 -fforce-recomp -package-env - -no-user-package-db
       -fdiagnostics-color=never -dcore-lint -dstg-lint)

reject() {
    local diagnostic=$1 status=0
    shift
    "$ghc" "${flags[@]}" -fno-code -c "$@" >reject.log 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Fq "[$diagnostic]" reject.log; then
        cat reject.log >&2
        printf 'Expected %s with exit 1, got exit %s\n' "$diagnostic" "$status" >&2
        return 1
    fi
}

for opt in O0 O2; do
    mkdir "$opt"
    (
        cd "$opt"
        flags+=(-"$opt")
        cp "$root/SystemDEErasedLogical.hs" .
        "$ghc" "${flags[@]}" SystemDEErasedLogical.hs -o logical
        ./logical

        for variant in PROGRAMMATIC NO_ARGUMENT WILDCARD BAD_DOMAIN; do
            reject GHC-43987 -D"$variant" SystemDEErasedLogical.hs
        done
        reject GHC-83865 -DWRONG_KIND SystemDEErasedLogical.hs
        reject GHC-39999 -DAMBIGUOUS SystemDEErasedLogical.hs
        grep -Eiq 'ambiguous|ambiguity' reject.log

        # Give the consumer only the interface and object, with no provider source.
        mkdir provider interfaces client
        cp "$root/SystemDEErasedLogicalProvider.hs" provider/
        (
            cd provider
            "$ghc" "${flags[@]}" -fomit-interface-pragmas -fno-write-source-equations \
                -hidir ../interfaces -odir ../interfaces -c SystemDEErasedLogicalProvider.hs
        )
        "$ghc" -B"$libdir" --show-iface interfaces/SystemDEErasedLogicalProvider.hi > provider.iface
        grep -Fq 'forall (c %L :: Colour).' provider.iface
        (
            cd client
            cp "$root/SystemDEErasedLogicalClient.hs" .
            "$ghc" "${flags[@]}" -i../interfaces -c SystemDEErasedLogicalClient.hs
            "$ghc" "${flags[@]}" SystemDEErasedLogicalClient.o \
                ../interfaces/SystemDEErasedLogicalProvider.o -o logical
            ./logical

            for variant in PROGRAMMATIC NO_ARGUMENT WILDCARD; do
                reject GHC-43987 -i../interfaces -D"$variant" SystemDEErasedLogicalClient.hs
            done
        )
    )
done
