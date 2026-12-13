# C bugs found during the Rust RTS rewrite

The [mixed RTS bug ledger](https://github.com/TharkunAB/dependent-ghc/blob/3477b33460/docs/rts/c-bug-ledger.md) records earlier triggers, observed C results, and corrections. Check each observation against this branch's upstream base before reporting it. The C RTS implementation files on this branch are unchanged from `f34b8b81b5`.

For each new bug, record the affected function and RTS way, exact input, observed C result, expected result, and a runnable reproduction. Keep the C correction separate from the Rust implementation. Do not treat a Rust/C difference as a C bug until the expected result has independent support.
