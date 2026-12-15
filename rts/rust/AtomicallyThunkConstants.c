#include "ClosureLayout.h"
#include "rts/storage/Closures.h"

/* Measure the atomically thunk payload for the selected RTS way. */
FIELD(THUNK_CODE, StgThunk, payload[0], StgClosure *);
OFFSET(THUNK_TYPE, THUNK_1_0);
