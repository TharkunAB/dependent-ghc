#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RtsFlags.h"
#include "RtsAPI.h"

#if !defined(THREADED_RTS)
#error Native scheduler worker requires the threaded RTS.
#endif

FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(TASK_LOCK, Task, lock, Mutex);
FIELD(TASK_ID, Task, id, OSThreadId);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_NODE, Task, node, uint32_t);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_RET, InCall, ret, StgClosure **);
FIELD(INCALL_RSTAT, InCall, rstat, SchedulerStatus);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(STATUS_SUCCESS, Success);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(FLAGS_IDLE_DELAY, RTS_FLAGS, GcFlags.idleGCDelayTime, Time);
FIELD(FLAGS_INTER_IDLE_WAIT, RTS_FLAGS, GcFlags.interIdleGCWait, Time);
FIELD(FLAGS_DO_IDLE_GC, RTS_FLAGS, GcFlags.doIdleGC, bool);
FIELD(FLAGS_TICK_INTERVAL, RTS_FLAGS, MiscFlags.tickInterval, Time);
FIELD(FLAGS_SET_AFFINITY, RTS_FLAGS, ParFlags.setAffinity, bool);
FIELD(FLAGS_NUMA, RTS_FLAGS, GcFlags.numa, bool);
OFFSET(NO_STATUS_VALUE, NoStatus);
