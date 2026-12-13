# Selectable Rust RTS roadmap

## Goal

Build the native x86-64 GNU/Linux RTS in Rust. Select it with `./configure --enable-rust-rts` before the compiler build. Keep the wired-in package name and unit ID `rts`. Keep the C RTS as the default build. Do not change its implementation files. Windows, Wasm, cross-compilation, and NUMA support are later targets.

The Rust build must replace C, Cmm, and assembly runtime objects. Rust source can use `asm!` and `global_asm!` where the STG calling convention requires machine instructions. The C headers define the public ABI. The two C files under `rts/rust/` measure layouts at build time; they are not runtime implementations.

## Current boundary

The source branch starts at upstream `f34b8b81b5`. The prior mixed RTS supplies 127 Rust modules and two C layout probes. Those modules implement operations from the old C RTS, but they still import C runtime functions. The old threaded build had 162 runtime C objects, 18 Cmm objects, and one assembly object in addition to the Rust objects. Its main Rust object had 163 unresolved imports. First-touch counts from that branch do not measure standalone readiness.

The current branch imports the Rust source and selects the object set in Hadrian. The default C object set remains unchanged. The Rust selection is not complete until it supplies the full symbol and ABI contract. A failed Rust link is a missing-implementation result, not a passing compiler build.

The first native batch supplies the eight time and process-statistics exports from `GetTime.c`, `posix/GetTime.c`, and `posix/OSStats.c`. A capped probe compared their results with the Linux clocks and `getrusage` (Pueue `20253`). Rust now also supplies the x86-64 `StgRun` and `StgReturn` entry assembly. A capped probe checked BaseReg, R1, stack alignment, and all six C callee-saved registers (Pueue `20263`). `readelf` decoded the intended DWARF expressions. The native adjustor templates and their descriptors also live in Rust source. Their 96 template bytes matched the original GNU assembler output. These checks cover isolated objects; a Rust-linked GHC build remains outstanding.

`./boot` and `./configure --enable-rust-rts` passed on this host (Pueue `20276`). The generated Hadrian configuration selects Rust 1.100.0. Rust now also exports the native page size, available processor count, and borrowed process environment. A capped probe compared these four exports with libc and the process environment (Pueue `20280`).

Hadrian rebuilt after the Rust selection changes under a 4 GiB cap (Pueue `20361`). This checks the build rules but does not build an RTS library.

All eight native `StgStartup.cmm` symbols now come from Rust, including the stop and forceIO return-frame tables. A build-time C probe supplies native layouts for each RTS way; only its constants are linked into Rust. Normal and profiling Rust objects compiled in Pueue `20317`; debug variants compiled before the return-table addition in `20311`. The two table prefixes matched the unchanged Cmm object byte for byte in both ways. A capped probe exercised the seven returning paths through Rust `StgRun` in normal and profiling layouts (Pueue `20319`). The fatal alignment path compiled but was not invoked. Hadrian has not yet built the new startup object as part of an RTS library.

Rust now exports all 19 functions from the opaque `Hash.c` API and six host-allocation functions from `RtsUtils.c`. The Rust hash uses a simple byte hash for new string tables. The allocator calls the host C library and exits on a nonzero allocation failure; it does not yet call the configurable failure hook. The threaded Rust object compiled in Pueue `20326` and no longer imports the C allocation functions or the old C hash-buffer helper. A capped C harness exercised duplicate keys, strings, growth, callbacks, removal, zeroed and aligned allocation through the Rust object (Pueue `20327`). That harness supplies `barf` for failure paths; it is not a Rust RTS link.

Rust now supplies the native `RtsMessages.c` diagnostics, including C variadic entry points, `va_list` forwarding, and configurable message hooks. The x86-64 entries save the SysV argument registers in Rust `global_asm!`. Capped probes checked integer, floating-point, stack, and `va_list` arguments, hook dispatch, system errors, and the fatal path in both a direct object link and a shared ELF link (Pueue `20348`, `20359`). The default Rust message text is simpler than the C diagnostic text. The Rust exit hook, native RTS-way queries, path suffix handling, signal raising, and profiling timestamp also passed capped probes (Pueue `20352`, `20355`). Four `RtsUtils.c` exports remain: `reportStackOverflow`, `reportHeapOverflow`, `exitHeapOverflow`, and `printRtsInfo`. These object-level probes do not establish an RTS link or compiler build.

## Work order

1. **Build contract.** Validate the native Rust toolchain, compile separate Rust objects for each RTS way, and record the selected objects. Keep C and Rust builds in separate build roots. Compare their package configuration, static archive members, shared symbols, and loader metadata.
2. **ABI and entry path.** Define the native `repr(C)` layouts and public exports. Move `StgRun`, `StgReturn`, adjustors, and Cmm entry code into Rust source and its assembly macros. Preserve the x86-64 STG register assignments and info-table layout. Use explicit GC context at Rust call boundaries; do not let an evacuation callback overwrite `r13`.
3. **Runtime foundation.** Move memory mapping, block allocation, heap allocation, closure construction, stable pointers, thread state, and startup/shutdown. Remove each C import from the Rust object after its Rust provider works through the public entry.
4. **Scheduler and I/O.** Move capabilities, tasks, scheduling, exceptions, timers, POSIX signals, condition waits, and the I/O managers used on this host. Resolve pthread cancellation and thread exit without unwinding through an incompatible Rust ABI.
5. **GC and object loading.** Move copying, compacting, nonmoving, weak pointers, static pointers, the ELF linker, GHCi loading, foreign exports, and adjustors. Exercise object unload and both static and shared RTS links.
6. **Remaining runtime paths.** Move profiling, debug checks, tracing, eventlog, HPC, statistics, primops, and the remaining Cmm behavior. Remove all native C, Cmm, and separate assembly runtime objects from the Rust library. Keep their source files for the default C build.
7. **Qualification.** Build GHC with the Rust RTS and use it to build GHC again on this host. Run the native RTS ways, GHCi, the whole GHC testsuite, and focused ABI checks against the C build. Record unsupported configurations and performance measurements. Then optimize and simplify the Rust code without new runtime dependencies.

## Proof and bug records

Use [Anneal](https://github.com/google/anneal) on bounded Rust functions with explicit specifications. The imported [selectbis pilot](anneal/README.md) passed as a selected-unit check with no taint reasons in Pueue `20236`. Its receipt is in the ignored `_build/anneal/` directory. It checks one scalar Rust function and leaves the foreign caller obligations open. It does not prove equivalence with C, the linked RTS, FFI code, or inline assembly. State each proof's source digest, assumptions, and exact scope. Use differential checks and compiler tests at the boundaries that Anneal does not model.

Record each C bug in the [bug ledger](c-bug-ledger.md) with the trigger, observed C result, expected result, affected RTS way, and a runnable reproduction. Keep the C fix and the Rust implementation separate when a correction is needed. The C implementation on this branch stays at upstream until a separately reviewed upstream fix lands.
