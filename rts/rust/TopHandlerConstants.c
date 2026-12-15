#include "ClosureLayout.h"

/* Measure the Weak# key field for each RTS way. */
FIELD(WEAK_KEY, StgWeak, key, StgClosure *);
GHC_STATIC_ASSERT(offsetof(StgWeak, header.info) == 0,
                  "Rust reads the Weak# info pointer at the closure base");
