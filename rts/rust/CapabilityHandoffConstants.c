#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Sparks.h"
#include "Schedule.h"

#if !defined(THREADED_RTS)
#error Native capability handoff requires the threaded RTS.
#endif

FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_RETURNING_HD, Capability, returning_tasks_hd, Task *);
FIELD(CAP_RETURNING_TL, Capability, returning_tasks_tl, Task *);
FIELD(CAP_N_RETURNING, Capability, n_returning_tasks, uint32_t);
FIELD(CAP_SPARE_WORKERS, Capability, spare_workers, Task *);
FIELD(CAP_N_SPARE_WORKERS, Capability, n_spare_workers, uint32_t);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_INBOX, Capability, inbox, Message *);
FIELD(CAP_PUT_MVARS, Capability, putMVars, struct PutMVar_ *);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_LOCK, Task, lock, Mutex);
FIELD(TASK_COND, Task, cond, Condition);
FIELD(TASK_WAKEUP, Task, wakeup, bool);
FIELD(TASK_NEXT, Task, next, Task *);
FIELD(TASK_NODE, Task, node, uint32_t);
FIELD(TASK_PREFERRED, Task, preferred_capability, int);
FIELD(TASK_RUNNING_FINALIZERS, Task, running_finalizers, bool);
FIELD(TASK_WORKER, Task, worker, bool);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_TASK, InCall, task, Task *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_PREV_STACK, InCall, prev_stack, InCall *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(SYNC_TYPE, PendingSync, type, SyncType);
FIELD(SYNC_IDLE, PendingSync, idle, bool *);
FIELD(SPARK_TOP, WSDeque, top, StgWord);
FIELD(SPARK_BOTTOM, WSDeque, bottom, StgWord);
OFFSET(SYNC_GC_PAR_VALUE, SYNC_GC_PAR);
OFFSET(MAX_SPARE_WORKERS_VALUE, MAX_SPARE_WORKERS);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
OFFSET(SCHED_SHUTTING_DOWN_VALUE, SCHED_SHUTTING_DOWN);
