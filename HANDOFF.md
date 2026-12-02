# Rust RTS handoff · 2 December 2026

The latest runtime change is `d5502d2560` on `rust-rts` after a rebase onto upstream GHC `56abdcf4b1`. It targets x86-64 GNU/Linux with Rust 1.100.0. Enable the mixed RTS with `./configure --enable-rust-rts`. [Pull request #2](https://github.com/TharkunAB/dependent-ghc/pull/2) · [Port roadmap](docs/rts/rust-port-roadmap.md)

## Verified work

- The rebased baseline at `c12fddbdea` built with Hadrian `quick`. The stage2 compiler reports version `10.1.20261202`. The build used the persistent worker after the stage1 libraries and compiler API were rebuilt for the new version.
- `c3bc290292` fixes compact-region liveness in C and adds a Haskell regression. `40e224cf7e` applies the matching Rust and FFI change. `015c081f4e` makes nonmoving weak-key processing and debug checks use the compact owner's descriptor.
- All four installed static RTS archives contain the corrected C and Rust objects. The four installed shared RTS libraries were relinked from existing objects. Each shared library has the same defined and undefined dynamic symbols as its preceding build.
- At `015c081f4e`, the original live interior-key check passed in normal, threaded copying, threaded nonmoving, and debug nonmoving static programs, and in all four shared RTS ways. A C-inspected witness at that revision confirmed that an unreachable interior key lost its weak pointer and ran its finalizer in copying and nonmoving threaded debug programs with static and shared RTS libraries.

Rust covers at least one operation in 54 of the 180 baseline C files. Complete C files by static build are 22 threaded release, 21 vanilla, 20 threaded debug, and 18 nonthreaded debug. Cmm has one partial file and no complete file out of 17.

## Latest C qualification

`38ceb64c80` makes nonmoving marking read the compact owner's sweep and mark flags. `cdb48939a5` makes the stable-name sweep classify interior compact pointers through their owner and run before dead large and compact objects are freed. The old RTS aborted in five of five debug/nonmoving runs of the extended regression. The marking change alone still failed; GDB found a stable-name pointee in a freed, poisoned compact block. With both C changes, five of five threaded-debug nonmoving runs passed. The test checks that each compact key resides in its region.

Direct builds replaced the three changed C objects in all four static archives and all four shared libraries. The shared libraries retained their defined and undefined dynamic symbol sets. The live-key check passed in 14 of 16 static/shared and copying/nonmoving combinations. Nonthreaded debug with nonmoving GC failed in both link modes with `checkClosure: found EVACUATED closure`. Stock GHC 9.14.1 failed the same way in five of five runs, before it reached the new interior-root case. The testsuite now registers the threaded nonmoving sanity way. C-only syntax checks passed for all three changed units in four configurations. A dead compact weak key cleared under copying and nonmoving GC in both the mixed RTS and stock GHC.

## Latest Rust coverage

`76c631e676` moves the liveness decision in `nonmovingIsAlive` to Rust. C checks heap membership, finds the owner of an interior compact pointer, and validates segment metadata in debug builds. Rust checks large and compact block flags and reads the segment mark bitmap against the snapshot boundary. The C path remains available for TSAN builds.

Direct builds installed the changed C and Rust objects in all four static archives and shared libraries. The shared libraries retained their defined and undefined dynamic symbol sets and load metadata. The compact regression passed in 14 supported static/shared copying/nonmoving combinations. A nonmoving workload with 512 live and 512 dead weak keys passed three Rust runs and three C-fallback runs, each reporting `(512,0,512)` for live keys, dead keys, and preserved stable-name identities. The final-source rebuild passed a threaded-debug nonmoving compact regression and three further Rust workload runs. C-only syntax checks passed in four configurations, including the TSAN fallback. The full Hadrian build at this revision remains pending.

`b148aafcb4` moves the three saved terminal-settings slots from `posix/TTY.c` into Rust. C retains the public get/set entries and terminal reset sequence. A direct pseudo-terminal comparison passed for C and Rust, including invalid descriptors, pointer replacement, terminal restoration, and preservation of the SIGTTOU mask. All four static archives and shared RTS libraries were rebuilt directly. Shared symbols and load metadata matched the preceding libraries. Haskell programs linked against each of the eight installed ways changed echo mode and restored it at shutdown. The static program contained the Rust get/set symbols; a dynamic program loaded this worktree's mixed RTS. The TSAN C fallback passed a syntax check.

`b8e0382b79` moves the six public `RtsSymbolInfo.c` operations to Rust, leaving C ABI wrappers that pass the `ObjectCode` table slot. Rust creates and searches the hash table, allocates metadata, and updates or queries weak and import flags. A direct C/Rust comparison through the public entries matched allocations, inserts, and final flags. Four direct static archives and four shared libraries retain the prior shared symbol sets and load metadata. Newly linked Haskell programs called the public entries in all eight ways and returned the expected result. The static binary contains the Rust functions, and the dynamic binary loads this worktree's mixed RTS. A GHCi weak-object smoke passed, but that compiler process uses its earlier linked RTS, so it does not qualify the new GHCi linker path. The TSAN C fallback passed a syntax check.

`d5502d2560` moves all four SSE2 64-bit lane minmax decisions to Rust. C retains the vector calling convention and copies each two-lane input and output across the FFI. A direct C/Rust comparison passed 100,000 vector pairs and matched checksums. Four static archives and four shared libraries retained their prior shared symbols and load metadata. The existing signed and unsigned Haskell SIMD regressions matched their golden output in all eight linked ways. The static binary contains the Rust minmax function, and the dynamic binary loads this worktree's mixed RTS. The TSAN C fallback passed a syntax check.

## Build and verification

Compile changed RTS C and Rust objects directly for each affected way. Replace the object in each static archive or relink the shared RTS from the existing objects. Check archive members, shared symbols, loaded library paths, and Haskell behavior. Use Hadrian's `quick` flavour for upstream rebases and integration milestones. Defer full `-O0` and `-O2` comparisons until the C files are covered and the RTS is pure Rust.

The full Hadrian build at `d5502d2560` remains pending. Its earlier RTS-only retry hit a 12 GiB job limit during library linking. The direct RTS builds and installed-library checks above passed. The generated stage1 compiler, libraries, and RTS outputs are in this worktree's `_build` directory.

## Open correctness work

The intermittent debug mark-queue assertion in `rts_clearMemory` remains open. Before the whole-segment clear port, the uninstrumented test failed at `NonMovingMark.c:534` in 2 of 10 mixed runs. Ten interleaved C-sweep controls passed. A second control that changed only free-block clearing failed in 2 of 12 mixed runs, while the mixed version failed in 3 of 12. A corrected direct harness ran 20 times against the installed debug/nonmoving RTS without reproducing the assertion. Isolate segment sweeping and publication next. [Public test](testsuite/tests/ffi/should_run/rts_clearMemory_c.c)
