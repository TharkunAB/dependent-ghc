#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "RtsFlags.h"

#if !defined(THREADED_RTS)
#error Native scheduler loop requires the threaded RTS.
#endif

OFFSET(MUTEX_SIZE, sizeof(Mutex));
OFFSET(COND_SIZE, sizeof(Condition));
GHC_STATIC_ASSERT(_Alignof(Mutex) <= 8, "Rust aligns the scheduler mutex");
GHC_STATIC_ASSERT(_Alignof(Condition) <= 8, "Rust aligns the scheduler condition");
FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_IN_HASKELL, Capability, in_haskell, bool);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN, Capability, n_run_queue, uint32_t);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_INTERRUPT, Capability, interrupt, int);
FIELD(CAP_IDLE, Capability, idle, uint32_t);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_RET, InCall, ret, StgClosure **);
FIELD(INCALL_RSTAT, InCall, rstat, SchedulerStatus);
FIELD(INCALL_TASK, InCall, task, Task *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_SAVED_ERRNO, StgTSO, saved_errno, StgWord32);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STOP_RESULT, StgDeadThreadFrame, result, StgClosure *);
FIELD(FLAGS_CTXT_SWITCH_TICKS, RTS_FLAGS, ConcFlags.ctxtSwitchTicks, int);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
OFFSET(SCHED_SHUTTING_DOWN_VALUE, SCHED_SHUTTING_DOWN);
OFFSET(THREAD_RUN_GHC, ThreadRunGHC);
OFFSET(THREAD_INTERPRET, ThreadInterpret);
OFFSET(THREAD_COMPLETE, ThreadComplete);
OFFSET(THREAD_KILLED, ThreadKilled);
OFFSET(RET_HEAP_OVERFLOW, HeapOverflow);
OFFSET(RET_STACK_OVERFLOW, StackOverflow);
OFFSET(RET_THREAD_YIELDING, ThreadYielding);
OFFSET(RET_THREAD_BLOCKED, ThreadBlocked);
OFFSET(RET_THREAD_FINISHED, ThreadFinished);
OFFSET(STATUS_SUCCESS, Success);
OFFSET(STATUS_KILLED, Killed);
OFFSET(STATUS_INTERRUPTED, Interrupted);
OFFSET(STATUS_HEAP_EXHAUSTED, HeapExhausted);
