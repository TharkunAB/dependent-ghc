# C bugs found during the Rust RTS rewrite

The [mixed RTS bug ledger](https://github.com/TharkunAB/dependent-ghc/blob/3477b33460/docs/rts/c-bug-ledger.md) records earlier triggers, observed C results, and corrections. Check each observation against this branch's upstream base before reporting it. The C RTS implementation files on this branch are unchanged from `f34b8b81b5`.

For each new bug, record the affected function and RTS way, exact input, observed C result, expected result, and a runnable reproduction. Keep the C correction separate from the Rust implementation. Do not treat a Rust/C difference as a C bug until the expected result has independent support.

## Observed: queued external MVar puts discard the supplied value

In the threaded C RTS, call `hs_try_putmvar_with_value(-1, mvar, value)` through an unsafe FFI call while the target capability is running. `rts/RtsAPI.c` queues only the MVar stable pointer, and `rts/Schedule.c` later puts `Unit_closure`. A public probe on the saved threaded RTS put `True` but read `False`; the corrected C path read `True`. The API promises to put the supplied value. The earlier mixed-RTS correction is `c109d986db`.

To reproduce with a C RTS build, apply the `hs_try_putmvar001` test changes from `c109d986db` to this branch and run that test with the C compiler. Its unsafe C callback calls `hs_try_putmvar_with_value(-1, mvar, rts_mkInt(cap, 37))`; the expected added output line is `37`. Keep the value in a stable pointer until the queued request runs, then free both stable pointers. This branch's default C RTS has not been rerun with the patched test.

## Source-documented race: adjacent blocks in `freeGroup`

`rts/sm/BlockAlloc.c:939-956` documents a C11 data race, tracked upstream as #18913. During parallel GC, `freeGroup` reads `next->free` and `prev->free` without owning those adjacent descriptors (`BlockAlloc.c:1007-1036`). Another collector can update either field. The source assumes that a torn value will not look like the free marker. No failing local run has been observed.

For a reproduction, build the default threaded C RTS with parallel GC and instrument `freeGroup`. Make two collectors free adjacent block groups at the same time. Record each descriptor's `free` writes and the neighboring reads while the groups coalesce. An isolated ThreadSanitizer run must remove the two `TSAN_ANNOTATE_BENIGN_RACE` calls for these reads; otherwise the annotations can hide the report. Keep this as an existing upstream issue, not a new local bug report.

## Candidate: startup event nodes without eventlog output

This is a source-derived hypothesis. The C behavior has not been measured. In a native `TRACING` RTS without `-l`, `RtsStartup.c:470-471,508` registers three callbacks through `postInitEvent`. `rts/eventlog/EventLog.c:327` allocates one node for each callback. `Trace.c:175-180` calls `freeEventLogging` only when `eventlog_enabled` is true. That function calls `resetInitEvents` at `rts/eventlog/EventLog.c:553-557`.

To reproduce, build the default C RTS from this branch and use its compiler as `C_GHC` below. Run the program without `+RTS -l`. Inspect the `postInitEvent` allocations and the `resetInitEvents` calls in Valgrind or with allocation counters. Repeated `hs_init`/`hs_exit` cycles are useful only if this RTS permits reinitialization.

```sh
cat >/tmp/rts-trace-init.c <<'EOF'
#include <HsFFI.h>
int main(int argc, char **argv) {
    hs_init(&argc, &argv);
    hs_exit();
    return 0;
}
EOF
"$C_GHC" -no-hs-main /tmp/rts-trace-init.c -o /tmp/rts-trace-init
valgrind --leak-check=full --show-leak-kinds=all /tmp/rts-trace-init
```

An observed retained node would support a small shutdown leak. The expected behavior is to release the registered nodes when the RTS exits, regardless of eventlog output. Do not report this candidate upstream before testing the exact C build.

## Candidate: late HPC module retains freed file data

This is a source-derived hypothesis. The C behavior has not been measured. Put `Tix [ TixModule "Late" 1 1 [7]]` in the `.tix` file before startup. After `startupHpc` reads that file, call `hs_hpc_module("Late", 1, 1, ticks)` with a one-word array. `Hpc.c:320-324` frees the file name and array, then clears `from_file`. It does not replace `modName` or `tixArr` in the hashed `HpcModuleInfo`. It also does not link that module into the exported `modules` list. A later hash lookup can read the freed name, and `hs_hpc_rootModule` can omit the registered module.

To reproduce, build the default C RTS from this branch. Set `HPCTIXFILE` to the prepared file. Call `hs_init`, then `hs_hpc_module` and `hs_hpc_rootModule` from a small C program linked with that RTS. Check whether the root list contains `Late`. Run the same program under Valgrind or AddressSanitizer and repeat the name lookup. The expected behavior is to retain the registered name and array and expose the module in the root list. Do not report this candidate upstream before running this reproduction.

## Candidate: HPC file count can exceed a registered tick array

This is a source-derived hypothesis. The C behavior has not been measured. Register a module with name `Count`, hash `1`, and one tick before `startupHpc`. Put `Tix [ TixModule "Count" 1 2 [3,4]]` in `HPCTIXFILE`. When `readTix` finds the registered module, `Hpc.c:155-174` checks the hash but does not check the tick count. Its loop writes both file ticks into the one-word registered array.

To reproduce, call `hs_hpc_module("Count", 1, 1, ticks)` from a C constructor before `hs_init`, then run `hs_init` with that file under AddressSanitizer or Valgrind. The expected behavior is to reject the mismatched count before copying ticks. Test the exact default C RTS from this branch before reporting the candidate upstream.

## Candidate: `tryTakeMVar#` omits a nonmoving write barrier

This is a source-derived hypothesis. The C behavior has not been measured. In `rts/PrimOps.cmm:1906-1916`, the no-waiter branch of `stg_takeMVarzh` clears `MVar.value` and calls `updateRemembSetPushPtr(val)` before returning the value. In `rts/PrimOps.cmm:1977-1982`, the equivalent `stg_tryTakeMVarzh` branch clears the field and returns the value without that call. The Rust port currently follows the C branch.

To reproduce, use the default C RTS with the nonmoving collector and at least two capabilities. Promote an MVar and its sole referenced value to the oldest generation. Run concurrent marking, then call `tryTakeMVar#` when the MVar has no waiting putter. Keep and inspect the returned value after collection. Run the same case with `takeMVar#` as the control, and use GC verification or a mark trace to check whether the value remains live. The expected behavior is to retain the removed value during concurrent marking. Report this candidate upstream only after a deterministic failing run or a stronger invariant proof.

## Source-documented bug: mask state in an `unsafePerformIO` stack

The upstream Cmm source identifies this bug in `rts/Exception.cmm:68-78`. The local C RTS behavior has not been measured. A thread evaluates an `unsafePerformIO` thunk inside `maskAsyncExceptions#`, blocks in an interruptible operation, and receives an asynchronous exception. The thunk can then hold a stack object with an `stg_unmaskAsyncExceptionszh_ret` frame. When another thread evaluates the thunk, that frame does not restore the second thread's original mask state.

For a reproduction, make the thunk block on an empty `MVar` inside `mask` or `mask_`. Start one thread to force it, wait until that thread blocks, and send it an asynchronous exception with `throwTo`. Start a second thread to force the same thunk. Record `getMaskingState` before and after the second evaluation, and run a control without `unsafePerformIO`. Instrument the retained stack frame if the scheduler timing makes the outcome unclear. Check this sequence with the default C RTS before reporting a local observation upstream.

## Candidate: maximum todo overflow grows without a new overflow

This is a source-derived hypothesis. The C behavior has not been measured. In `rts/Stats.c:559-568`, `stat_endGC` adds the greater of the current collection's overflow count and the previous cumulative `max_n_todo_overflow` value to that same cumulative value. After parallel collections with counts 2 and 0, this calculation produces 4. A maximum over those collections would remain 2. The Rust statistics port currently follows the C calculation for parity.

To reproduce, use the default C RTS and a small C harness that initializes its statistics state. Call `stat_endGC` twice with `par_n_threads=2`, supplying `max_n_todo_overflow=2` and then `0`. Read `RTSStats.max_n_todo_overflow` through `getRTSStats`. Mock or initialize the other `stat_endGC` dependencies so both calls complete without a live heap. Compare the observed value with 2. Keep the two collection inputs and the returned statistics record when preparing an upstream report.

## Candidate: SIGTSTP restores every saved terminal state on fd 0

This is a source-derived hypothesis. The default C RTS behavior has not been measured. In `rts/posix/Signals.c:450-470`, `sigtstp_handler` saves terminal attributes for each managed descriptor from 0 through 2, but the restore loop calls `tcsetattr(0, TCSANOW, &ts[fd])` for every descriptor. If stderr has a different terminal state from stdin, the loop can overwrite stdin with stderr's state and leave stderr unrestored. The Rust port calls `tcsetattr(fd, ...)` for the matching descriptor.

To reproduce, connect stdin and stderr to different pseudoterminals. Change an attribute on each, have the default C RTS save both descriptors, send SIGTSTP, resume with SIGCONT, and read attributes from both descriptors. Compare with the pre-stop values and with a control process that restores each descriptor by its own number. Retain the descriptor setup and attribute values for an upstream report.

## Candidate: compact fixup ignores a frozen array failure

This is a source-derived hypothesis. The default C RTS behavior has not been measured. In `rts/sm/CNF.c:893-906`, `fixup_mut_arr_ptrs` returns false when a frozen pointer array contains a pointer that cannot be adjusted. The `MUT_ARR_PTRS_FROZEN_*` branch in `fixup_block` at `rts/sm/CNF.c:965-969` discards that result. `fixup_loop` can then adjust the root and return success even though the array still contains an invalid pointer. The Rust fixup provider propagates the failure.

To reproduce, import a serialized compact with a frozen pointer array. Force relocation of its blocks and alter one serialized array element to point into the current heap but outside every old block range in the fixup table. Call `compactFixupPointers` with the default C RTS and check whether it returns a non-null root while leaving the bad element in place. A control with an ordinary constructor pointer outside the table should fail. Retain the serialized blocks, old and new ranges, and returned root for an upstream report.

## Candidate: compact fixup skips an old address outside the current heap

This is a source-derived hypothesis. The default C RTS behavior has not been measured. In `rts/sm/CNF.c:863-891`, `fixup_one_pointer` returns success for an address outside the importing process's current heap before it consults the old-block fixup table. An old serialized block address can lie outside that current range. The root or an object field can then remain stale even though its old block appears in the table. The Rust fixup searches the old ranges first and accepts an unmatched pointer as static only when it is outside the current heap.

To reproduce, import a compact whose saved block addresses are outside the current process's heap reservation. Make the imported root and one payload pointer refer to those saved addresses, then call `compactFixupPointers` with the default C RTS. Check whether it returns a non-null root that still refers to the saved address. Compare with a compact whose saved addresses happen to fall inside the current heap, and retain both address maps for an upstream report.

## Candidate: concurrent capability resize releases an old count

This is a source-derived hypothesis. The default C RTS behavior has not been measured. In the threaded `setNumCapabilities` at `rts/Schedule.c:2135`, `old_n_capabilities` is read before `rts_lock` and `stopAllCapabilities` at lines 2151-2154. The function later calls `releaseAllCapabilities(old_n_capabilities, ...)` at line 2230. Another resize can increase `n_capabilities` while the second caller waits for `rts_lock`. The second caller can then stop more capabilities than its earlier count records. The Rust provider reads the count after it owns the synchronization. A focused Rust probe simulated a count increase during lock acquisition (Pueue `21417`); this does not reproduce the C behavior.

To reproduce, build the default threaded C RTS with a maximum of at least three capabilities. Start with one capability. Run two bound OS threads that call `setNumCapabilities` concurrently. Hold the second thread between its initial count read and `rts_lock`. Let the first thread grow the count to two, then release the second thread. Check whether the second call releases both capabilities and whether a later capability acquisition completes. Record both counts at the second caller's `stopAllCapabilities` and `releaseAllCapabilities`. A C result that retains a claimed capability would support this candidate.
