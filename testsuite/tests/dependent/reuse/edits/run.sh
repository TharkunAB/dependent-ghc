#!/usr/bin/env bash
# run.sh: compile a module, edit it, and compile it again with -freuse-definitions. The result must be the same as that
# of a new build with the flag: the exit status, the messages, and the whole interface with its usages.
# Print for each edit the result and the functions that GHC reused. Module P has a function with a position in its Core. Only
# the object file shows the position.
set -uo pipefail
HC=$1; OPTS=$2; here=$PWD; export HC OPTS here

edited() { # DIR MODULE EDIT...: the sources with the edits
  mkdir -p "$1"; cp "$here/edits/Base.hs" "$1/"; local dir=$1 mod=$2; shift 2
  { sed -n 1p "$here/edits/$mod.hs"; echo "#define VERSION $*"; for e in "$@"; do echo "#define $e"; done
    [ $# != 0 ] || echo "#define UNCHANGED"
    # CPP keeps the line numbers of a block that it skips, so MOVED adds lines here.
    case " $* " in *" MOVED "*) printf '\n\n\n' ;; esac
    sed -n '2,$p' "$here/edits/$mod.hs"; } > "$dir/$mod.hs"; }

compile() { # DIR MODULE LOG FLAG...: compile the module in the directory
  (cd "$1" && mod=$2 && log=$3 && shift 3 && { "$HC" $OPTS -v0 -no-link -package-env - -outputdir out --make "$@" "$mod.hs" > "$log" 2>&1; echo $? > "$log.exit"; }); }

interface() { # DIR MODULE: the interface, and the positions in the object file
  (cd "$1" && [ ! -e "out/$2.hi" ] || { "$HC" --show-iface "out/$2.hi" 2>&1; grep -ao "$2\.hs:[0-9(][-0-9:,()]*|[a-z]* [a-z]*" "out/$2.o"; }); }
export -f edited compile interface

one() { # MODULE-EDIT
  local case=$1 mod=${1%%-*} edit=${1#*-} reuse="-freuse-definitions" dump="-ddump-reused-definitions -ddump-to-file"
  [ "$mod" = M ] || reuse="$reuse -O1"
  edited "$case/again" "$mod"; compile "$case/again" "$mod" first $reuse $dump; cp -r "$case/again" "$case/compared"
  for d in again compared new; do edited "$case/$d" "$mod" "$edit"; done
  compile "$case/again" "$mod" log $reuse $dump
  compile "$case/compared" "$mod" log $reuse $dump -dcheck-reused-definitions
  compile "$case/new" "$mod" log $reuse
  local same=yes
  [ "$(cat "$case/again/first.exit")" = 0 ] || same="NO: first build"
  cmp -s "$case/again/log.exit" "$case/new/log.exit" || same="NO: exit status"
  cmp -s "$case/again/log" "$case/new/log" || same="NO: messages"
  cmp -s "$case/compared/log.exit" "$case/new/log.exit" || same="NO: comparison"
  # After an error, the interface is that of the last good build.
  if [ "$(cat "$case/new/log.exit")" = 0 ]; then cmp -s <(interface "$case/again" "$mod") <(interface "$case/new" "$mod") || same="NO: interface"; fi
  printf '%s: exit %s, as a new build: %s, reused: %s\n' "$case" "$(cat "$case/again/log.exit")" "$same" \
    "$(cat "$case"/again/out/*.dump-reused-definitions 2> /dev/null | sed -nE 's/^ *([^ :]+): reused,.*/\1/p' | tr '\n' ' ')" > "$case/result"
}
export -f one
cases="M-NOTHING M-EDIT M-ADDED M-MOVED M-METHOD M-SYNONYM M-LOOP M-EXPORTS P-EDIT P-MOVED"
printf '%s\n' $cases | xargs -P 4 -I{} bash -c 'one {}'
for c in $cases; do cat "$c/result"; done
