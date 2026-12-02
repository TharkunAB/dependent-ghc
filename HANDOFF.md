# Rust RTS handoff · 2 December 2026

The latest runtime change is `015c081f4e` on `rust-rts` after a rebase onto upstream GHC `56abdcf4b1`. It targets x86-64 GNU/Linux with Rust 1.100.0. Enable the mixed RTS with `./configure --enable-rust-rts`. The published branch still has the history from before this rebase. [Pull request #2](https://github.com/TharkunAB/ghc/pull/2) · [Port roadmap](docs/rts/rust-port-roadmap.md)

## Verified work

- The rebased baseline at `c12fddbdea` built with Hadrian `quick`. The stage2 compiler reports version `10.1.20261202`. The build used the persistent worker after the stage1 libraries and compiler API were rebuilt for the new version.
- `c3bc290292` fixes compact-region liveness in C and adds a Haskell regression. `40e224cf7e` applies the matching Rust and FFI change. `015c081f4e` makes nonmoving weak-key processing and debug checks use the compact owner's descriptor.
- All four installed static RTS archives contain the corrected C and Rust objects. The four installed shared RTS libraries were relinked from existing objects. Each shared library has the same defined and undefined dynamic symbols as its preceding build.
- The live interior compact key retains its weak pointer and stable name in normal, threaded copying, threaded nonmoving, and debug nonmoving static programs. All four shared RTS ways pass the live-key check. The original C-inspected witness also confirms that an unreachable interior key loses its weak pointer and runs its finalizer in copying and nonmoving threaded debug programs, with both static and shared RTS libraries.

Rust covers at least one operation in 50 of the 180 baseline C files. Complete C files by static build are 20 threaded release, 19 vanilla, 18 threaded debug, and 16 nonthreaded debug. Cmm has one partial file and no complete file out of 17.

## Build and verification

Compile changed RTS C and Rust objects directly for each affected way. Replace the object in each static archive or relink the shared RTS from the existing objects. Check archive members, shared symbols, loaded library paths, and Haskell behavior. Use Hadrian's `quick` flavour for upstream rebases and integration milestones. Defer full `-O0` and `-O2` comparisons until the C files are covered and the RTS is pure Rust.

The full Hadrian build at `015c081f4e` remains pending. Its RTS-only retry hit a 12 GiB job limit during library linking. The direct RTS builds and installed-library checks above passed. The generated stage1 compiler, libraries, and RTS outputs are in this worktree's `_build` directory.

## Open correctness work

The intermittent debug mark-queue assertion in `rts_clearMemory` remains open. Before the whole-segment clear port, the uninstrumented test failed at `NonMovingMark.c:534` in 2 of 10 mixed runs. Ten interleaved C-sweep controls passed. A second control that changed only free-block clearing failed in 2 of 12 mixed runs, while the mixed version failed in 3 of 12. Isolate segment sweeping and publication next. [Public test](testsuite/tests/ffi/should_run/rts_clearMemory_c.c)
