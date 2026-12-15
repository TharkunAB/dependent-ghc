#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "rts/RtsToHsIface.h"
#include "rts/storage/GC.h"

/* Measure thread-control fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(THREAD_YIELDING_VALUE, ThreadYielding);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
