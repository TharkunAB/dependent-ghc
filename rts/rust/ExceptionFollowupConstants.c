#include "ClosureLayout.h"
#include "Capability.h"
#include "RaiseAsync.h"

/* Measure exception message and return fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, MessageThrowTo *);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.throwto, MessageThrowTo *);
FIELD(MSG_INFO, MessageThrowTo, header.info, const StgInfoTable *);
FIELD(MSG_LINK, MessageThrowTo, link, MessageThrowTo *);
FIELD(MSG_SOURCE, MessageThrowTo, source, StgTSO *);
FIELD(MSG_TARGET, MessageThrowTo, target, StgTSO *);
FIELD(MSG_EXCEPTION, MessageThrowTo, exception, StgClosure *);
OFFSET(MSG_WORDS, sizeofW(MessageThrowTo));
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
OFFSET(THREAD_FINISHED_VALUE, ThreadFinished);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(WHY_MASK, BlockInfoForceNonClosure - 1);
OFFSET(BLOCKED_ON_MVAR_VALUE, BlockedOnMVar);
OFFSET(BLOCKED_ON_MVAR_READ_VALUE, BlockedOnMVarRead);
OFFSET(BLOCKED_ON_MSG_THROWTO_VALUE, BlockedOnMsgThrowTo);
OFFSET(BLOCKED_ON_STM_VALUE, BlockedOnSTM);
OFFSET(BLOCKED_ON_READ_VALUE, BlockedOnRead);
OFFSET(BLOCKED_ON_WRITE_VALUE, BlockedOnWrite);
OFFSET(BLOCKED_ON_DELAY_VALUE, BlockedOnDelay);
OFFSET(SPIN_COUNT_VALUE, SPIN_COUNT);
OFFSET(THROWTO_SUCCESS_VALUE, THROWTO_SUCCESS);
