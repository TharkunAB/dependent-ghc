# C bugs found during the Rust RTS rewrite

The [mixed RTS bug ledger](https://github.com/TharkunAB/dependent-ghc/blob/3477b33460/docs/rts/c-bug-ledger.md) records earlier triggers, observed C results, and corrections. Check each observation against this branch's upstream base before reporting it. The C RTS implementation files on this branch are unchanged from `f34b8b81b5`.

For each new bug, record the affected function and RTS way, exact input, observed C result, expected result, and a runnable reproduction. Keep the C correction separate from the Rust implementation. Do not treat a Rust/C difference as a C bug until the expected result has independent support.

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
