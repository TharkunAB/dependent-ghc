#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "RtsFlags.h"
#include "sm/Storage.h"

#if !defined(THREADED_RTS)
#error Native scheduler shutdown currently requires the threaded RTS.
#endif

/* Measure scheduler shutdown and thread-list fields for this RTS way. */
FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_RUN_COUNT, Capability, n_run_queue, uint32_t);
FIELD(CAP_SPARE_WORKERS, Capability, spare_workers, Task *);
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_SAVED_MUT_LISTS, Capability, saved_mut_lists, bdescr **);
FIELD(CAP_CURRENT_SEGMENTS, Capability, current_segments, struct NonmovingSegment **);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
OFFSET(GENERATION_BYTES, sizeof(generation));
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
OFFSET(SCHED_SHUTTING_DOWN_VALUE, SCHED_SHUTTING_DOWN);
OFFSET(BLOCKED_ON_CCALL_VALUE, BlockedOnCCall);
OFFSET(BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE, BlockedOnCCall_Interruptible);
