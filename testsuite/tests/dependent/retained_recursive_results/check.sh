#!/usr/bin/env bash
set -euo pipefail

src=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ghc=("$(realpath "${1:?expected compiler}")")
if [[ ${2:-} ]]; then ghc+=("-B$2"); fi
run=$(mktemp -d "$src/repeat.XXXXXXXX")

for opt in 0 2; do (
    mkdir -p "$run/O$opt/"{provider,consumer}
    cd "$run/O$opt"
    flags=(-XGHC2024 -no-user-package-db -package-env - -i -v0 -O"$opt"
           -fdiagnostics-color=never -Wno-missing-body-imports -fwrite-totality -dcore-lint -dstg-lint)
    "${ghc[@]}" "${flags[@]}" -c "$src/RepeatProvider.hs" -outputdir provider
    "${ghc[@]}" --show-iface provider/RepeatProvider.hi >provider.iface
    for owner in repeatVec repeatOne repeatTwo; do
        grep -Eq "^[[:space:]]+axiom D:(early:)?T:$owner$" provider.iface
    done
    if grep -Eq '^[[:space:]]+axiom D:(early:)?[TU]:loopVec$' provider.iface; then exit 1; fi

    cd consumer
    cp "$src/Repeat"{Proof,WrongOrder,Loop,Run}.hs .
    compile() {
        "${ghc[@]}" "${flags[@]}" -i../provider -c "$@"
    }
    compile RepeatProof.hs
    reject() {
        local file=$1 expected
        shift
        if compile "$file.hs" >"$file.log" 2>&1 ||
           ! grep -Fq '[GHC-83865]' "$file.log" ||
           grep -Eqi 'panic!|internal error|Core Lint errors' "$file.log"; then
            cat "$file.log" >&2
            exit 1
        fi
        for expected in "$@"; do
            grep -Fq "$expected" "$file.log" || { cat "$file.log" >&2; exit 1; }
        done
    }
    reject RepeatWrongOrder 'wrongOrder _ _ _ = Refl' 'wrongPayload = Refl'
    reject RepeatLoop 'loop _ = Refl'
    compile RepeatRun.hs
    "${ghc[@]}" -no-user-package-db -package-env - -v0 -rtsopts RepeatRun.o ../provider/RepeatProvider.o -o probe
    timeout 30 ./probe +RTS -M512m -RTS >Run.stdout
    grep -Fxq '[False,True]' Run.stdout
    printf 'O%s checked retained descent, scope and demand\n' "$opt"
); done
