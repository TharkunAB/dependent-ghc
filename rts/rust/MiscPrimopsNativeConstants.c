#include "ClosureLayout.h"
#include "Capability.h"

/* Measure the noDuplicate, keepAlive, and annotation stack fields. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(KEEP_ALIVE_C, StgKeepAliveFrame, c, StgClosure *);
FIELD(ANN_ANN, StgAnnFrame, ann, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(KEEP_ALIVE_FRAME_BYTES, sizeof(StgKeepAliveFrame));
OFFSET(ANN_FRAME_BYTES, sizeof(StgAnnFrame));
OFFSET(FRAME_CHECK_BYTES, sizeof(StgKeepAliveFrame) + sizeof(StgWord));
OFFSET(GC_FRAME_BYTES, 3 * sizeof(StgWord));
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(ANN_FRAME_TYPE, ANN_FRAME);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
#if defined(TICKY_TICKY)
OFFSET(TICKY_ENABLED, 1);
#else
OFFSET(TICKY_ENABLED, 0);
#endif
GHC_STATIC_ASSERT(sizeof(StgAnnFrame) == sizeof(StgKeepAliveFrame),
                  "annotation and keepAlive frames must have the same size");
