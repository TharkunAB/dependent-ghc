#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Sparks.h"
#include "STM.h"
#include "Schedule.h"
#include "RtsFlags.h"
#include "sm/Storage.h"

#if !defined(THREADED_RTS)
#error Native scheduler helpers require the threaded RTS.
#endif

FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_INBOX, Capability, inbox, Message *);
FIELD(CAP_PUT_MVARS, Capability, putMVars, PutMVar *);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_RETURNING, Capability, n_returning_tasks, uint32_t);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN, Capability, n_run_queue, uint32_t);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(CAP_NURSERY, Capability, r.rCurrentNursery, bdescr *);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(MESSAGE_LINK, Message, link, Message *);
FIELD(PUT_MVAR_HANDLE, PutMVar, mvar, StgStablePtr);
FIELD(PUT_MVAR_LINK, PutMVar, link, PutMVar *);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_TASK, InCall, task, Task *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(SPARK_TOP, WSDeque, top, StgInt);
FIELD(SPARK_BOTTOM, WSDeque, bottom, StgInt);
FIELD(FLAGS_MIGRATE, RTS_FLAGS, ParFlags.migrate, bool);
FIELD(FLAGS_ALLOC_GRACE, RTS_FLAGS, GcFlags.allocLimitGrace, StgWord);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(IFACE_UNIT, HsIface, Z0T_closure, StgClosure *);
FIELD(IFACE_ALLOC_EXCEPTION, HsIface, allocationLimitExceeded_closure, StgClosure *);
FIELD(IFACE_ALLOC_HOOK, HsIface, runAllocationLimitHandler_closure, StgClosure *);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(TSO_LOCKED_BIT, TSO_LOCKED);
OFFSET(TSO_ALLOC_LIMIT_BIT, TSO_ALLOC_LIMIT);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
