#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"
#include "Sparks.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS)
#error Native scheduler GC requires the threaded RTS.
#endif

FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_RUN_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_N_RUN, Capability, n_run_queue, uint32_t);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(CAP_SPARK_GCD, Capability, spark_stats.gcd, StgWord);
FIELD(CAP_HPLIM, Capability, r.rHpLim, StgPtr);
FIELD(CAP_HPALLOC, Capability, r.rHpAlloc, StgWord);
FIELD(CAP_CURRENT_NURSERY, Capability, r.rCurrentNursery, bdescr *);
FIELD(CAP_NURSERY, Capability, r.rNursery, nursery *);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(INCALL_TASK, InCall, task, Task *);
FIELD(SYNC_TYPE, PendingSync, type, SyncType);
FIELD(SPARK_TOP, WSDeque, top, StgInt);
FIELD(SPARK_BOTTOM, WSDeque, bottom, StgInt);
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
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_HEAP_GRACE, RTS_FLAGS, GcFlags.heapLimitGrace, StgWord);
FIELD(FLAGS_HEAP_PROFILE_INTERVAL, RTS_FLAGS, ProfFlags.heapProfileInterval, Time);
FIELD(FLAGS_DO_HEAP_PROFILE, RTS_FLAGS, ProfFlags.doHeapProfile, uint32_t);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(GC_CONFIG_SIZE, sizeof(struct GcConfig));
OFFSET(SYNC_GC_SEQ_VALUE, SYNC_GC_SEQ);
OFFSET(SYNC_GC_PAR_VALUE, SYNC_GC_PAR);
OFFSET(SCHED_INTERRUPTING_VALUE, SCHED_INTERRUPTING);
OFFSET(SCHED_SHUTTING_DOWN_VALUE, SCHED_SHUTTING_DOWN);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BDESC_SIZE, sizeof(bdescr));
