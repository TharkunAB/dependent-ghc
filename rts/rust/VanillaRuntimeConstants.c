#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "RtsFlags.h"
#include "RtsAPI.h"
#include "STM.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if defined(THREADED_RTS)
#error Vanilla runtime layout requires the non-threaded RTS.
#endif

FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_IN_HASKELL, Capability, in_haskell, bool);
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(CAP_N_SUSPENDED_CCALLS, Capability, n_suspended_ccalls, uint32_t);
FIELD(CAP_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN, Capability, n_run_queue, uint32_t);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_INTERRUPT, Capability, interrupt, int);
FIELD(CAP_IDLE, Capability, idle, uint32_t);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_HPLIM, Capability, r.rHpLim, StgPtr);
FIELD(CAP_HPALLOC, Capability, r.rHpAlloc, StgWord);
FIELD(CAP_CURRENT_NURSERY, Capability, r.rCurrentNursery, bdescr *);
FIELD(CAP_NURSERY, Capability, r.rNursery, nursery *);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_SAVED_MUT_LISTS, Capability, saved_mut_lists, bdescr **);
FIELD(CAP_CURRENT_SEGMENTS, Capability, current_segments, struct NonmovingSegment **);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(TASK_RUNNING_FINALIZERS, Task, running_finalizers, bool);
FIELD(INCALL_NEXT, InCall, next, InCall *);
FIELD(INCALL_PREV, InCall, prev, InCall *);
FIELD(INCALL_SUSPENDED_TSO, InCall, suspended_tso, StgTSO *);
FIELD(INCALL_SUSPENDED_CAP, InCall, suspended_cap, Capability *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(INCALL_RET, InCall, ret, StgClosure **);
FIELD(INCALL_RSTAT, InCall, rstat, SchedulerStatus);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_BLOCK_UNUSED, StgTSO, block_info.unused, StgClosure *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, MessageThrowTo *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_SAVED_ERRNO, StgTSO, saved_errno, StgWord32);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STOP_RESULT, StgDeadThreadFrame, result, StgClosure *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(FLAGS_CTXT_SWITCH_TICKS, RTS_FLAGS, ConcFlags.ctxtSwitchTicks, int);
FIELD(FLAGS_ALLOC_GRACE, RTS_FLAGS, GcFlags.allocLimitGrace, StgWord);
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_HEAP_GRACE, RTS_FLAGS, GcFlags.heapLimitGrace, StgWord);
FIELD(FLAGS_HEAP_PROFILE_INTERVAL, RTS_FLAGS, ProfFlags.heapProfileInterval, Time);
FIELD(FLAGS_DO_HEAP_PROFILE, RTS_FLAGS, ProfFlags.doHeapProfile, uint32_t);
FIELD(IFACE_ALLOC_EXCEPTION, HsIface, allocationLimitExceeded_closure, StgClosure *);
FIELD(IFACE_ALLOC_HOOK, HsIface, runAllocationLimitHandler_closure, StgClosure *);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
FIELD(IFACE_RUN_MAIN, HsIface, runMainIO_closure, StgClosure *);
FIELD(NURSERY_N_BLOCKS, nursery, n_blocks, memcount);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BDESC_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
OFFSET(GENERATION_BYTES, sizeof(generation));
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BDESC_SIZE, sizeof(bdescr));
OFFSET(GC_CONFIG_SIZE, sizeof(struct GcConfig));
OFFSET(TSO_ALLOC_LIMIT_BIT, TSO_ALLOC_LIMIT);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_INTERPRET_VALUE, ThreadInterpret);
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(RET_HEAP_OVERFLOW_VALUE, HeapOverflow);
OFFSET(RET_STACK_OVERFLOW_VALUE, StackOverflow);
OFFSET(RET_THREAD_YIELDING_VALUE, ThreadYielding);
OFFSET(RET_THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(RET_THREAD_FINISHED_VALUE, ThreadFinished);
OFFSET(STATUS_SUCCESS_VALUE, Success);
OFFSET(STATUS_KILLED_VALUE, Killed);
OFFSET(STATUS_INTERRUPTED_VALUE, Interrupted);
OFFSET(STATUS_HEAP_EXHAUSTED_VALUE, HeapExhausted);
OFFSET(NO_STATUS_VALUE, NoStatus);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
OFFSET(SCHED_SHUTTING_DOWN_VALUE, SCHED_SHUTTING_DOWN);
OFFSET(BLOCKED_ON_CCALL_VALUE, BlockedOnCCall);
OFFSET(BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE, BlockedOnCCall_Interruptible);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
