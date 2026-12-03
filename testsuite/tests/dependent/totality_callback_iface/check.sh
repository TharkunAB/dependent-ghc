#!/bin/sh
set -eu

compile() {
    compiler=$1
    shift
    "$compiler" -v0 -fforce-recomp -i -i. -Wall -Werror \
        -fomit-interface-pragmas -fignore-interface-pragmas \
        -fno-write-source-equations "$@"
}

# Extract the IdInfo of just the named declaration.
declaration() {
    awk -v binding="$2" '
        $0 ~ "^  " binding "[[:space:]]*$" { candidate = $0; next }
        candidate != "" {
            if (/^  +::/) { found = 1; print candidate }
            candidate = ""
        }
        $0 ~ "^  " binding "[[:space:]]+::" { found = 1 }
        found && !/^  / { exit }
        found { print }
        END { if (!found) exit 1 }
    ' "$1"
}

check_client() (
    name=$1
    binding=$2
    iface=$3
    dir=$4
    expectation=$5
    shift 5
    mkdir -p "$dir"
    cp "$name.hs" "$iface" "$dir/"
    cd "$dir"
    if compile "$@" -fwrite-totality -Werror=non-total-bindings -c "$name.hs" > client.log 2>&1; then
        [ "$expectation" = total ] || {
            echo "Unexpected totality verdict for $name.$binding in $dir"
            exit 1
        }
        "$1" --show-iface "$name.hi" > client.iface
        declaration client.iface "$binding" > client.decl
        grep -Fxq '  Totality: total' client.decl || { cat client.decl; exit 1; }
    else
        if [ "$expectation" = total ] ||
            ! grep -Fq 'GHC-92842' client.log ||
            ! grep -Eq "Binding .*${binding}.* could not be verified as total" client.log; then
            cat client.log
            exit 1
        fi
    fi
)

check_provider() (
    iface=$1
    shift
    if grep -E '^  (SourceTable|type family T:|axiom D:T:)' "$iface"; then
        echo "Unexpected source equations in $iface"
        exit 1
    fi
    for binding in "$@"; do
        declaration "$iface" "$binding" > "${iface%/*}/$binding.decl"
        if grep -F 'Unfolding:' "${iface%/*}/$binding.decl"; then
            echo "Unexpected unfolding for $binding in $iface"
            exit 1
        fi
    done
)

for opt in 0 2; do
    out=O$opt
    provider=$out/provider
    no_record=$out/no-record
    mkdir -p "$provider" "$no_record"
    compile "$@" "-O$opt" -fwrite-totality -outputdir "$provider" -c CallbackProvider.hs
    compile "$@" "-O$opt" -fwrite-totality -outputdir "$provider" -c VisitProvider.hs
    compile "$@" "-O$opt" -fno-write-totality -outputdir "$no_record" -c CallbackProvider.hs
    "$1" --show-iface "$provider/CallbackProvider.hi" > "$provider/provider.iface"
    "$1" --show-iface "$provider/VisitProvider.hi" > "$provider/visit.iface"
    "$1" --show-iface "$no_record/CallbackProvider.hi" > "$no_record/provider.iface"
    check_provider "$provider/provider.iface" scanFields scanWrap scanBadWrap scanRefed
    check_provider "$provider/visit.iface" visit scan localStep
    check_provider "$no_record/provider.iface" scanFields
    if grep -E '^  (Totality|CallbackSubterm):' "$no_record/provider.iface"; then
        echo "Unexpected totality record in $no_record/provider.iface"
        exit 1
    fi

    for binding in scanFields scanWrap scanBadWrap scanRefed visit scan; do
        grep -Fxq '  Totality: total' "$provider/$binding.decl" || {
            cat "$provider/$binding.decl"
            exit 1
        }
    done
    grep -Fxq '  CallbackSubterm: {arity = 3, callback = 0, root = 2}' "$provider/scanFields.decl" || {
        cat "$provider/scanFields.decl"
        exit 1
    }
    grep -Fxq '  CallbackSubterm: {arity = 3, callback = 0, root = 2}' "$provider/scanWrap.decl" || {
        cat "$provider/scanWrap.decl"
        exit 1
    }
    if grep -Fq '  CallbackSubterm:' "$provider/scanBadWrap.decl"; then
        cat "$provider/scanBadWrap.decl"
        exit 1
    fi
    grep -Fxq '  CallbackSubterm: {arity = 2, callback = 0, root = 1}' "$provider/visit.decl" || {
        cat "$provider/visit.decl"
        exit 1
    }
    grep -Fxq '  CallbackSubterm: {arity = 3, callback = 0, root = 2}' "$provider/scan.decl" || {
        cat "$provider/scan.decl"
        exit 1
    }
    grep -Fxq '  Totality: total' "$provider/localStep.decl" || {
        cat "$provider/localStep.decl"
        exit 1
    }
    if grep -Fq '  CallbackSubterm:' "$provider/scanRefed.decl"; then
        cat "$provider/scanRefed.decl"
        exit 1
    fi

    check_client CurriedClient curriedStep "$provider/CallbackProvider.hi" "$out/curried" total "$@" "-O$opt"
    check_client RefedClient repeatResult "$provider/CallbackProvider.hi" "$out/refed" unknown "$@" "-O$opt"
    check_client VisitClient bad "$provider/VisitProvider.hi" "$out/visit" unknown "$@" "-O$opt"
    check_client ParametricClient importedStep "$provider/VisitProvider.hi" "$out/parametric" total "$@" "-O$opt"
    check_client CurriedClient curriedStep "$no_record/CallbackProvider.hi" "$out/without-record" unknown "$@" "-O$opt"
done
