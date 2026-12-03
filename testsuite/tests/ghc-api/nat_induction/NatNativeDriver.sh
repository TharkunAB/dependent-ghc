#!/usr/bin/env bash
set -euo pipefail

compiler=$(realpath "$1")
libdir=$(realpath "$2")
fixtures=$PWD
work=$(mktemp -d "$PWD/nat-driver.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export GHC_ENVIRONMENT=-
ghc=("$compiler" "-B$libdir" -v0 -package-env - -no-user-package-db)
flag=-fchecked-native-nat-transport
mkdir -p "$work/src/Sample" "$work/interfaces" "$work/objects"
source="$work/src/Sample/WholeTransport.hs"
cp "$fixtures/Rows.hs" "$work/src/Sample/Rows.hs"
cp "$fixtures/WholeTransport.hs" "$source"
dirs=(-i"$work/src" -hidir "$work/interfaces" -odir "$work/objects")
iface="$work/interfaces/Sample/WholeTransport.hi"
obj="$work/objects/Sample/WholeTransport.o"
cd "$work"

"${ghc[@]}" -c "${dirs[@]}" "$work/src/Sample/Rows.hs"
compile() {
    "${ghc[@]}" -c "${dirs[@]}" "$@" "$source"
}
refuse() {
    local reason=$1
    shift
    if compile "$@" > refused.log 2>&1; then
        echo "unexpected native driver success: $*" >&2
        exit 1
    fi
    grep -Fq "$reason" refused.log || { cat refused.log >&2; exit 1; }
}

refuse '[GHC-93017]'
compile "$flag"
test -f "$iface"
test -f "$obj"
"${ghc[@]}" --show-iface "$iface" > interface.txt
grep -Fq 'interface Sample.WholeTransport [self-recomp]' interface.txt
grep -Fq 'Sample.Rows' interface.txt
if grep -Fq 'rightIdentity' interface.txt; then exit 1; fi
nm -a "$obj" > symbols.txt
grep -Fq 'SampleziWholeTransport_transport_closure' symbols.txt
if grep -Fq 'rightIdentity' symbols.txt; then exit 1; fi
printf 'PASS one-shot checked transport with separate interface and object directories\n'

sha256sum "$iface" "$obj" > old.sha
touch -t 200001010000 "$iface" "$obj"
stat -c '%y' "$iface" "$obj" > old-times.txt
compile "$flag"
stat -c '%y' "$iface" "$obj" > new-times.txt
diff -u old-times.txt new-times.txt
refuse '[GHC-93017]' -fno-checked-native-nat-transport
sha256sum --quiet -c old.sha
printf 'PASS unchanged producer is reused, changing the opt-in flag forces a recheck\n'

refuse 'Assembler' "$flag" -fforce-recomp -pgma /bin/false
sha256sum --quiet -c old.sha
sed 's/rightIdentity Start = Refl/rightIdentity Start = error "bottom"/' "$source" > bottom.hs
cp bottom.hs "$source"
refuse 'base must return Refl' "$flag"
sha256sum --quiet -c old.sha
cp "$fixtures/WholeTransport.hs" "$source"
printf 'PASS assembler and proof failure preserve the existing pair\n'

rm "$iface"
compile "$flag"
test -f "$iface"
test -f "$obj"
printf 'PASS missing interface forces recovery with an existing object\n'

refuse 'expected distinct source, interface and object paths' \
    "$flag" -fforce-recomp -o "$work/collision" -ohi "$work/collision"
test ! -e "$work/collision"
refuse 'unsupported checked native transport compilation mode' "$flag" -fno-code
refuse 'unsupported checked native transport compilation mode' "$flag" -fwrite-ide-info
printf 'PASS unsupported modes and artifact collisions are refused\n'

sed "1i{-# OPTIONS_GHC $flag #-}" "$fixtures/WholeTransport.hs" > "$source"
sed -e 's/import Sample.Transport (retag)/import Sample.WholeTransport (transport)/' \
    -e 's/relay = retag /relay = transport /' "$fixtures/RowClient.hs" > "$work/src/Client.hs"
for opt in 0 2; do
    "${ghc[@]}" --make -i"$work/src" -outputdir "$work/make-$opt" \
        "-O$opt" -dcore-lint -dstg-lint "$work/src/Client.hs" -o "$work/client-$opt"
    nm -u "$work/make-$opt/Main.o" > symbols.txt
    grep -Eq 'SampleziWholeTransport_transport_(info|closure)$' symbols.txt
    result=$("$work/client-$opt")
    test "$result" = '(17,27,True,True)'
    printf 'PASS mixed --make graph -O%s %s\n' "$opt" "$result"
done

check_example() {
    local case_name=$1 label=$2 expected=$3 provider="NatNative${1}Transport" client="NatNative${1}Client"
    local opt here result variant status
    for opt in 0 2; do
        here="$work/$case_name-$opt"
        mkdir -p "$here"/{provider,client,interfaces}
        cp "$fixtures/NativeNatSchema.hs" "$fixtures/$provider.hs" "$here/provider/"
        cp "$fixtures/$client.hs" "$here/client/"
        (
            cd "$here/provider"
            flags=("-O$opt" -dcore-lint -dstg-lint -odir ../interfaces -hidir ../interfaces)
            "${ghc[@]}" "${flags[@]}" -c NativeNatSchema.hs
            "${ghc[@]}" "${flags[@]}" -i../interfaces "$flag" -c "$provider.hs"
        )
        (
            cd "$here/client"
            "${ghc[@]}" "-O$opt" -dcore-lint -dstg-lint -i -i../interfaces -c "$client.hs"
            nm -u "$client.o" | grep -Eq "${provider}_transport_(info|closure)$"
            "${ghc[@]}" "$client.o" ../interfaces/NativeNatSchema.o "../interfaces/$provider.o" -o run
            result=$(./run)
            test "$result" = "$expected"
            printf 'PASS source-hidden %s transport -O%s %s\n' "$label" "$opt" "$result"
            if [[ "$case_name" == List && "$opt" == 0 ]]; then
                for variant in PROGRAMMATIC_TAIL PUNNED_NIL PARTIAL_BIT; do
                    status=0
                    "${ghc[@]}" -fforce-recomp -fno-code -i -i../interfaces -D"$variant" \
                        -c "$client.hs" > rejected.log 2>&1 || status=$?
                    [[ "$status" == 1 ]] && grep -Fq '[GHC-43987]' rejected.log || {
                        cat rejected.log >&2
                        exit 1
                    }
                done
                printf 'REJECT programmatic tail, punned type constructor and partial list field\n'
                "${ghc[@]}" -fforce-recomp -dcore-lint -dstg-lint -i -i../interfaces -DNO_PUNS -c "$client.hs"
                "${ghc[@]}" "$client.o" ../interfaces/NativeNatSchema.o "../interfaces/$provider.o" -o run-no-puns
                test "$(./run-no-puns)" = "$expected"
                printf 'PASS source-hidden list transport NoListTuplePuns %s\n' "$expected"
            fi
        )
    done
}
check_example Double doubling '(17,19)'
check_example List list '([False,True],[False])'
