#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RaiseAsync.h"

/* Measure async-exception queue fields for the selected RTS way. */
FIELD(MSG_INFO, MessageThrowTo, header.info, const StgInfoTable *);
FIELD(MSG_LINK, MessageThrowTo, link, MessageThrowTo *);
FIELD(MSG_SOURCE, MessageThrowTo, source, StgTSO *);
FIELD(MSG_TARGET, MessageThrowTo, target, StgTSO *);
FIELD(MSG_EXCEPTION, MessageThrowTo, exception, StgClosure *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.throwto, MessageThrowTo *);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, MessageThrowTo *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(MVAR_INFO, StgMVar, header.info, const StgInfoTable *);
FIELD(MVAR_HEAD, StgMVar, head, StgMVarTSOQueue *);
FIELD(MVAR_TAIL, StgMVar, tail, StgMVarTSOQueue *);
FIELD(QUEUE_LINK, StgMVarTSOQueue, link, StgMVarTSOQueue *);
#if defined(THREADED_RTS)
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(INCALL_NEXT, InCall, next, InCall *);
FIELD(INCALL_SUSPENDED_TSO, InCall, suspended_tso, StgTSO *);
FIELD(INCALL_TASK, InCall, task, Task *);
#endif
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(WHY_MASK, BlockInfoForceNonClosure - 1);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(BLOCKED_ON_MVAR_VALUE, BlockedOnMVar);
OFFSET(BLOCKED_ON_MVAR_READ_VALUE, BlockedOnMVarRead);
OFFSET(BLOCKED_ON_BLACKHOLE_VALUE, BlockedOnBlackHole);
OFFSET(BLOCKED_ON_MSG_THROWTO_VALUE, BlockedOnMsgThrowTo);
OFFSET(BLOCKED_ON_STM_VALUE, BlockedOnSTM);
OFFSET(BLOCKED_ON_CCALL_VALUE, BlockedOnCCall);
OFFSET(BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE, BlockedOnCCall_Interruptible);
OFFSET(BLOCKED_ON_READ_VALUE, BlockedOnRead);
OFFSET(BLOCKED_ON_WRITE_VALUE, BlockedOnWrite);
OFFSET(BLOCKED_ON_DELAY_VALUE, BlockedOnDelay);
OFFSET(BLOCKED_ON_DO_PROC_VALUE, BlockedOnDoProc);
OFFSET(THREAD_MIGRATING_VALUE, ThreadMigrating);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(SPIN_COUNT_VALUE, SPIN_COUNT);
OFFSET(THROWTO_SUCCESS_VALUE, THROWTO_SUCCESS);
OFFSET(THROWTO_BLOCKED_VALUE, THROWTO_BLOCKED);
