#include "ClosureLayout.h"
#include "Capability.h"

/* Measure the run queue fields for each RTS way. */
FIELD(CAP_RUN_QUEUE_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_QUEUE_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN_QUEUE, Capability, n_run_queue, uint32_t);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_BLOCK_UNUSED, StgTSO, block_info.unused, StgTSO *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
OFFSET(TSO_LOCKED_VALUE, TSO_LOCKED);
OFFSET(THREAD_MIGRATING_VALUE, ThreadMigrating);
