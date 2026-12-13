#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "STM.h"

/* Measure capability fields for the selected native RTS way. */
OFFSET(CAPABILITY_BYTES, sizeof(Capability));
OFFSET(CAPABILITY_ALIGNMENT_VALUE, CAPABILITY_ALIGNMENT);
OFFSET(MAX_CAPABILITIES_VALUE, MAX_N_CAPABILITIES);
OFFSET(MAX_NUMA_NODES_VALUE, MAX_NUMA_NODES);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_RUN_QUEUE_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_QUEUE_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_SAVED_MUT_LISTS, Capability, saved_mut_lists, bdescr **);
FIELD(CAP_CURRENT_SEGMENTS, Capability, current_segments, struct NonmovingSegment **);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(CAP_FREE_TVAR_WATCH_QUEUE, Capability, free_tvar_watch_queues, StgTVarWatchQueue *);
FIELD(CAP_FREE_TREC_CHUNKS, Capability, free_trec_chunks, StgTRecChunk *);
FIELD(CAP_FREE_TREC_HEADERS, Capability, free_trec_headers, StgTRecHeader *);
FIELD(CAP_IN_HASKELL, Capability, in_haskell, bool);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(CAP_HP_LIM, Capability, r.rHpLim, StgPtr);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_INTERRUPT, Capability, interrupt, int);
FIELD(CAP_F_EAGER_BLACKHOLE, Capability, f.stgEagerBlackholeInfo, StgWord);
FIELD(CAP_F_GC_ENTER, Capability, f.stgGCEnter1, StgFunPtr);
FIELD(CAP_F_GC_FUN, Capability, f.stgGCFun, StgFunPtr);
FIELD(CAP_REG_CCCS, Capability, r.rCCCS, CostCentreStack *);
FIELD(CAP_REG_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
FIELD(TASK_CAP, Task, cap, Capability *);
#if defined(THREADED_RTS)
OFFSET(CAP_LOCK, offsetof(Capability, lock));
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_INBOX, Capability, inbox, Message *);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
#endif
FIELD(FLAGS_NUMA, RTS_FLAGS, GcFlags.numa, bool);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_CAPABILITIES, RTS_FLAGS, ParFlags.nCapabilities, uint32_t);
