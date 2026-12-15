#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "Threads.h"

#if !defined(THREADED_RTS)
#error Native foreign-call suspension currently requires the threaded RTS.
#endif

/* Measure foreign-call ownership and suspended InCall links. */
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_IN_HASKELL, Capability, in_haskell, bool);
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(CAP_N_SUSPENDED_CCALLS, Capability, n_suspended_ccalls, uint32_t);
FIELD(CAP_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_NEXT, InCall, next, InCall *);
FIELD(INCALL_PREV, InCall, prev, InCall *);
FIELD(INCALL_SUSPENDED_TSO, InCall, suspended_tso, StgTSO *);
FIELD(INCALL_SUSPENDED_CAP, InCall, suspended_cap, Capability *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_BLOCK_UNUSED, StgTSO, block_info.unused, StgClosure *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, MessageThrowTo *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(BLOCKED_ON_CCALL_VALUE, BlockedOnCCall);
OFFSET(BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE, BlockedOnCCall_Interruptible);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
