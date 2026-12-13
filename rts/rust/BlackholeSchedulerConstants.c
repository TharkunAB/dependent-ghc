#include "ClosureLayout.h"
#include "Capability.h"

FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_BQ, StgTSO, bq, StgBlockingQueue *);
FIELD(TSO_ID, StgTSO, id, StgThreadID);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.closure, StgClosure *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(BQ_LINK, StgBlockingQueue, link, StgBlockingQueue *);
FIELD(BQ_BH, StgBlockingQueue, bh, StgClosure *);
FIELD(BQ_OWNER, StgBlockingQueue, owner, StgTSO *);
FIELD(BQ_QUEUE, StgBlockingQueue, queue, MessageBlackHole *);
FIELD(MSG_LINK, MessageBlackHole, link, MessageBlackHole *);
FIELD(MSG_TSO, MessageBlackHole, tso, StgTSO *);
FIELD(MSG_BH, MessageBlackHole, bh, StgClosure *);
FIELD(WAKE_MSG_TSO, MessageWakeup, tso, StgTSO *);
OFFSET(BQ_WORDS, sizeofW(StgBlockingQueue));
OFFSET(WAKE_MSG_WORDS, sizeofW(MessageWakeup));
OFFSET(NOT_BLOCKED, NotBlocked);
OFFSET(BLOCKED_ON_MVAR, BlockedOnMVar);
OFFSET(BLOCKED_ON_MVAR_READ, BlockedOnMVarRead);
OFFSET(BLOCKED_ON_MSG_THROWTO, BlockedOnMsgThrowTo);
OFFSET(BLOCKED_ON_STM, BlockedOnSTM);
OFFSET(BLOCKED_ON_BLACKHOLE, BlockedOnBlackHole);
OFFSET(THREAD_MIGRATING, ThreadMigrating);
OFFSET(WHY_BLOCKED_MASK, 15);
OFFSET(SPIN_COUNT_RTS, SPIN_COUNT);
