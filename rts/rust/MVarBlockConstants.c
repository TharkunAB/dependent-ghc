#include "ClosureLayout.h"
#include "Capability.h"

/* Measure MVar block return fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
