#include "ClosureLayout.h"
#include "Task.h"

/* Measure the bound Task and InCall fields for each RTS way. */
OFFSET(TASK_SIZE, sizeof(Task));
OFFSET(INCALL_SIZE, sizeof(InCall));
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(TASK_N_SPARE, Task, n_spare_incalls, uint32_t);
FIELD(TASK_SPARE, Task, spare_incalls, InCall *);
FIELD(TASK_WORKER, Task, worker, bool);
FIELD(TASK_STOPPED, Task, stopped, bool);
FIELD(TASK_PREFERRED, Task, preferred_capability, int);
FIELD(TASK_ALL_NEXT, Task, all_next, Task *);
FIELD(TASK_ALL_PREV, Task, all_prev, Task *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_SUSPENDED_TSO, InCall, suspended_tso, StgTSO *);
FIELD(INCALL_TASK, InCall, task, Task *);
FIELD(INCALL_PREV_STACK, InCall, prev_stack, InCall *);
FIELD(INCALL_NEXT, InCall, next, InCall *);
#if defined(THREADED_RTS)
FIELD(TASK_ID, Task, id, OSThreadId);
OFFSET(TASK_COND, offsetof(Task, cond));
OFFSET(TASK_LOCK, offsetof(Task, lock));
GHC_STATIC_ASSERT(sizeof(OSThreadId) == sizeof(size_t),
                  "Rust stores the native OS thread ID in one word");
#endif
