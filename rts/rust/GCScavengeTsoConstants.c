#include "ClosureLayout.h"
#include "Task.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native TSO scanning requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.closure, StgClosure *);
FIELD(TSO_DIRTY, StgTSO, dirty, StgWord32);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_LABEL, StgTSO, label, StgArrBytes *);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, struct MessageThrowTo_ *);
FIELD(TSO_BQ, StgTSO, bq, StgBlockingQueue *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
OFFSET(BLOCK_INFO_CLOSURE_MASK, 24);
