#!/usr/bin/env bash
set -euo pipefail

src=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ghc=("$(realpath "${1:?expected compiler}")")
if [[ $# -ge 2 ]]; then ghc+=("-B$2"); fi
run=$(mktemp -d "$src/forward.XXXXXXXX")
flags=(-XGHC2024 -no-user-package-db -package-env - -v0 -fforce-recomp -i
       -fdiagnostics-color=never -Wno-missing-body-imports -dcore-lint -dstg-lint)

for opt in 0 2; do
    for exposure in checked opaque; do
        variant="$run/O$opt/$exposure"
        mkdir -p "$variant"/{provider,consumer}
        (
            cd "$variant"
            if [[ $exposure == opaque ]]; then
                sed 's/produce (\.\.)/produce/' "$src/Callee.hs" >Callee.hs
                sed -e 's/produceAll (\.\.)/produceAll/' -e 's/tag (\.\.)/tag/' "$src/AllCallee.hs" >AllCallee.hs
            else
                cp "$src/"{Callee,AllCallee}.hs .
            fi
            compile() {
                "${ghc[@]}" "${flags[@]}" -O"$opt" -fenable-rewrite-rules \
                    -fno-omit-interface-pragmas -fno-ignore-interface-pragmas -c "$@"
            }
            compile Callee.hs -outputdir provider
            compile "$src/Caller.hs" -iprovider -outputdir provider
            compile AllCallee.hs -outputdir provider
            compile "$src/AllCaller.hs" -iprovider -outputdir provider
            "${ghc[@]}" --show-iface provider/AllCaller.hi >AllCaller.iface
            "${ghc[@]}" --show-iface provider/Callee.hi >Callee.iface
            "${ghc[@]}" --show-iface provider/Caller.hi >Caller.iface
            if [[ $exposure == checked ]]; then
                grep -Eq '^[[:space:]]+axiom D:(early:)?T:produce$' Callee.iface || {
                    cat Callee.iface >&2
                    exit 1
                }
            elif grep -Eq '^[[:space:]]+axiom D:(early:)?T:produce$' Callee.iface; then
                cat Callee.iface >&2
                exit 1
            fi
            cd consumer
            cp "$src/"{Proof,WrongDomain,WrongResult,WrongOrder,OrderRun,AllProof,DropProof,AllWrongDomain,AllWrongResult}.hs .
            reject() {
                local file=$1 codes=$2
                shift 2
                if compile -i../provider "$file" "$@" >"$file.log" 2>&1 ||
                   ! grep -Eq "\\[GHC-($codes)\\]" "$file.log" ||
                   grep -Eqi 'panic!|internal error' "$file.log"; then
                    cat "$file.log" >&2
                    return 1
                fi
            }
            if [[ $exposure == checked ]]; then
                compile -i../provider Proof.hs >Proof.log 2>&1 || { cat Proof.log >&2; exit 1; }
                grep -Eq '^[[:space:]]+axiom D:(early:)?T:forward$' ../Caller.iface
                reject WrongResult.hs '05617|83865'

                grep -Eq '^[[:space:]]+axiom D:(early:)?T:forwardSwap$' ../Caller.iface
                reject WrongOrder.hs '05617|83865'
                grep -Fq 'wrongOrder _ _ _ = Refl' WrongOrder.hs.log

                compile -i../provider OrderRun.hs
                "${ghc[@]}" -v0 -no-user-package-db -package-env - -rtsopts \
                    OrderRun.o ../provider/{Callee,Caller}.o -o order-probe
                timeout 30 ./order-probe +RTS -M1G -RTS >order.stdout
                grep -Fxq '((False,True),(True,False))' order.stdout

                mkdir ../rules
                compile -i../provider "$src/Rules.hs" -ohi ../rules/Rules.hi -o ../rules/Rules.o
                "${ghc[@]}" --show-iface ../rules/Rules.hi >rules.iface
                grep -Fq 'change-produce' rules.iface
                sed -e 's/module Proof/module RuledProof/' \
                    -e '/^import Callee/i import Rules ()' Proof.hs >RuledProof.hs
                reject RuledProof.hs 83605 -i../rules
                grep -Fq 'A rewrite rule can change the result of' RuledProof.hs.log
                grep -Fq 'produce' RuledProof.hs.log
            else
                reject Proof.hs '05617|83865'
                if grep -Eq '^[[:space:]]+axiom D:(early:)?T:forward$' ../Caller.iface; then
                    cat ../Caller.iface >&2
                    exit 1
                fi
            fi
            reject WrongDomain.hs '18872|25897|83865'
            if [[ $exposure == checked ]]; then
                for fixture in AllProof DropProof; do
                    compile -i../provider "$fixture.hs" >"$fixture.log" 2>&1 || { cat "$fixture.log" >&2; exit 1; }
                done
                reject AllWrongDomain.hs 83865
                reject AllWrongResult.hs 83865
                grep -Fq 'wrongResult _ _ = Refl' AllWrongResult.hs.log
            else
                reject AllProof.hs '05617|83605|83865'
                reject DropProof.hs '05617|83605|83865'
            fi
            for owner in allForward dropFromResult; do
                if grep -Eq "^[[:space:]]+axiom D:(early:)?T:$owner$" ../AllCaller.iface; then
                    [[ $exposure == checked ]] || { cat ../AllCaller.iface >&2; exit 1; }
                elif [[ $exposure == checked ]]; then
                    cat ../AllCaller.iface >&2
                    exit 1
                fi
            done
        )
    done
    printf 'PASS checked retained forwarding at -O%s\n' "$opt"
done
