# Anneal pilot for the selectbis descriptor check

Anneal `0.2.0-alpha.18` checks the native x86-64 Linux
`ghc_rust_selectbis_fd_in_range` function in `rts/rust/selectbis.rs`. The
specification requires safety for every pair of initialized 32-bit integer
arguments. It also checks six boundary results. These include a negative
descriptor, zero, a descriptor below the 1,024 limit, and the limit itself.
The proof uses the captured Rust MIR. It does not prove the result for every
input pair.

Install and run the pinned alpha from the repository root. Set
`ANNEAL_INSTALL_ROOT` to a different directory if needed.

```sh
ANNEAL_INSTALL_ROOT=${ANNEAL_INSTALL_ROOT:-_build/anneal}
cargo install --locked --root "$ANNEAL_INSTALL_ROOT" cargo-anneal@0.2.0-alpha.18
anneal_bin="$ANNEAL_INSTALL_ROOT/bin/cargo-anneal"
"$anneal_bin" setup
"$anneal_bin" verify --request docs/rts/anneal/request.json \
  --receipt-out _build/anneal/selectbis-receipt.json
```

Check that the command exits with status zero and that the receipt reports
`selected_unit_verified`, no taint reasons, and the source digest for
`rts/rust/selectbis.rs`. Read `foreign_entry_contracts` in the receipt. The
C caller must pass initialized integers, use the matching signature, and
link to this Rust definition. The request names the actual source file and its
exported C ABI symbol. The receipt covers this selected function under
Anneal's experimental scalar MIR model. The RTS builds this Rust crate with
optimization level 2. Anneal captures it with optimization level 0. This
proof does not verify the linked RTS binary or other targets.
