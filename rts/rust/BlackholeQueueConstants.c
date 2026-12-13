#include "ClosureLayout.h"
#include "Capability.h"

/* Measure blackhole queue fields for the selected RTS way. */
FIELD(TSO_BQ, StgTSO, bq, StgBlockingQueue *);
FIELD(BQ_LINK, StgBlockingQueue, link, StgBlockingQueue *);
FIELD(BQ_BH, StgBlockingQueue, bh, StgClosure *);
FIELD(BQ_OWNER, StgBlockingQueue, owner, StgTSO *);
FIELD(BQ_QUEUE, StgBlockingQueue, queue, MessageBlackHole *);
FIELD(MSG_LINK, MessageBlackHole, link, MessageBlackHole *);
FIELD(MSG_TSO, MessageBlackHole, tso, StgTSO *);
FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
