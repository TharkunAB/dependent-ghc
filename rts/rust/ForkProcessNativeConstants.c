#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "RtsAPI.h"
#include "rts/RtsToHsIface.h"

#if !defined(THREADED_RTS)
#error Native forkProcess requires the threaded RTS.
#endif

FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN, Capability, n_run_queue, uint32_t);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(CAP_N_SUSPENDED_CCALLS, Capability, n_suspended_ccalls, uint32_t);
FIELD(CAP_SPARE_WORKERS, Capability, spare_workers, Task *);
FIELD(CAP_N_SPARE_WORKERS, Capability, n_spare_workers, uint32_t);
FIELD(CAP_RETURNING_HD, Capability, returning_tasks_hd, Task *);
FIELD(CAP_RETURNING_TL, Capability, returning_tasks_tl, Task *);
FIELD(CAP_N_RETURNING, Capability, n_returning_tasks, uint32_t);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_LOCK, Task, lock, Mutex);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(IFACE_RUN_MAIN, HsIface, runMainIO_closure, StgClosure *);
OFFSET(BLOCKED_ON_CCALL_VALUE, BlockedOnCCall);
OFFSET(BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE, BlockedOnCCall_Interruptible);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(STATUS_SUCCESS_VALUE, Success);
