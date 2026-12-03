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
"$transport" "$libdir" "$example/retag-declaration.hs-boot" "$work/transport" \
    -package-env - -no-user-package-db -package-db "$db" -package-id sample-rows-1 \
    -this-unit-id sample-transport-1 -O2 > paths.txt
printf '%s\n' "$work/transport/Sample/Transport.hi" "$work/transport/Sample/Transport.o" > expected.txt
diff -u expected.txt paths.txt
ar rcs "$work/transport/libHSsample-transport-1.a" "$work/transport/Sample/Transport.o"
register sample-transport Sample.Transport "$work/transport" "$base_id sample-rows-1"

cp "$example/RowClient.hs" "$work/client"
cd "$work/client"
"${ghc[@]}" --make -i -O2 -dcore-lint -dstg-lint \
    -package-db "$db" -package-id sample-rows-1 -package-id sample-transport-1 \
    -outputdir build RowClient.hs -o client
nm -u build/Main.o | grep -Eq 'SampleziTransport_retag_(info|closure)$'
result=$(./client)
test "$result" = 27
printf 'Source-hidden client returned %s\n' "$result"
