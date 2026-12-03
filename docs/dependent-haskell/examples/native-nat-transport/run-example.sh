#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 4 ]]; then
    echo 'usage: run-example.sh GHC GHC_PKG LIBDIR NAT_TRANSPORT' >&2
    exit 2
fi
compiler=$(realpath "$1")
pkg_tool=$(realpath "$2")
libdir=$(realpath "$3")
transport=$(realpath "$4")
example=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/nat-source.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export GHC_ENVIRONMENT=-
ghc=("$compiler" "-B$libdir" -v0 -package-env - -no-user-package-db)
pkg=("$pkg_tool" "--global-package-db=$libdir/package.conf.d" --no-user-package-db)
db="$work/packages"
"${pkg[@]}" init "$db"
base_id=$("${pkg[@]}" field base id --simple-output)
mkdir -p "$work/rows/Sample" "$work/elsewhere" "$work/client"

register() {
    local package=$1 module=$2 library=$3 dependencies=$4
    local conf="$work/$package.conf"
    cat > "$conf" <<DATA
name: $package
version: 1
id: $package-1
key: $package-1
exposed: True
exposed-modules: $module
import-dirs: $library
library-dirs: $library
hs-libraries: HS$package-1
depends: $dependencies
DATA
    "${pkg[@]}" --package-db "$db" register "$conf" > /dev/null
}

"${ghc[@]}" -this-unit-id sample-rows-1 -c "$example/Rows.hs" \
    -o "$work/rows/Sample/Rows.o" -ohi "$work/rows/Sample/Rows.hi"
ar rcs "$work/rows/libHSsample-rows-1.a" "$work/rows/Sample/Rows.o"
register sample-rows Sample.Rows "$work/rows" "$base_id"

cd "$work/elsewhere"
compile_proof() {
    "$transport" "$libdir" "$example/retag-declaration.hs-boot" "$2" \
        --proof "$example/RetainedProof.hs" "$1" \
        -package-env - -no-user-package-db -package-db "$db" -package-id sample-rows-1 \
        -this-unit-id sample-transport-1 -O2
}
compile_proof rightIdentity "$work/transport" > paths.txt
printf '%s\n' "$work/transport/Sample/Transport.hi" "$work/transport/Sample/Transport.o" > expected.txt
diff -u expected.txt paths.txt
"${ghc[@]}" --show-iface "$work/transport/Sample/Transport.hi" \
    | grep -F 'addDependentFile' | grep -Fq "$example/RetainedProof.hs"
printf 'PASS retained source proof produced a normal transport\n'
ar rcs "$work/transport/libHSsample-transport-1.a" "$work/transport/Sample/Transport.o"
register sample-transport Sample.Transport "$work/transport" "$base_id sample-rows-1"

reject_proof() {
    if compile_proof "$1" "$work/$1" > refused.log 2>&1; then
        echo "unexpected proof success: $1" >&2
        exit 1
    fi
    grep -Fq "$2" refused.log || { cat refused.log >&2; exit 1; }
    test ! -e "$work/$1"
    printf 'REJECT %s | %s\n' "$1" "$2"
}
reject_proof bottomProof 'base must return Refl'
reject_proof unrelatedProof 'recursive call does not name this declaration'
reject_proof wrongPredecessor 'recursive argument is not the lexical predecessor'
reject_proof reversedProof "proof equality must match the transport's ordered indices"
reject_proof otherFamily "proof equality must match the transport's ordered indices"
reject_proof programmaticProof 'proof must bind a retained logical variable of the declared Nat kind'

cp "$example/RowClient.hs" "$work/client"
cd "$work/client"
for opt in 0 2; do
    "${ghc[@]}" --make -i "-O$opt" -dcore-lint -dstg-lint \
        -package-db "$db" -package-id sample-rows-1 -package-id sample-transport-1 \
        -outputdir "build-$opt" RowClient.hs -o "client-$opt"
    nm -u "build-$opt/Main.o" | grep -Eq 'SampleziTransport_retag_(info|closure)$'
    result=$("./client-$opt")
    test "$result" = '(17,27,True,True)'
    printf 'PASS source-hidden client -O%s %s\n' "$opt" "$result"
done
