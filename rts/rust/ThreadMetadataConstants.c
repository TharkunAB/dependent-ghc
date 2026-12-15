#include "ClosureLayout.h"
#include "Capability.h"

/* Measure thread metadata fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_LABEL, StgTSO, label, StgArrBytes *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(CAP_NO, Capability, no, uint32_t);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(BLOCKED_THREAD_COMPLETE_VALUE, BlockedThreadComplete);
OFFSET(BLOCKED_THREAD_KILLED_VALUE, BlockedThreadKilled);
OFFSET(WHY_BLOCKED_MASK, BlockInfoForceNonClosure - 1);
OFFSET(TSO_LOCKED_VALUE, TSO_LOCKED);
