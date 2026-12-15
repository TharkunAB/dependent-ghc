#include "ClosureLayout.h"

/* Measure the thread fields used by the native public API. */
FIELD(TSO_ID, StgTSO, id, StgWord64);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
OFFSET(TSO_ALLOC_LIMIT_FLAG, TSO_ALLOC_LIMIT);
