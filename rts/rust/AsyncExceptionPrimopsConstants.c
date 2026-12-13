#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"

/* Measure async-exception fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, void *);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.closure, StgClosure *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(BLOCKED_ON_MSG_THROWTO_VALUE, BlockedOnMsgThrowTo);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
