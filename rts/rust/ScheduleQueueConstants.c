#include "ClosureLayout.h"
#include "Capability.h"

/* Measure the run queue fields for each RTS way. */
FIELD(CAP_RUN_QUEUE_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_QUEUE_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN_QUEUE, Capability, n_run_queue, uint32_t);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
