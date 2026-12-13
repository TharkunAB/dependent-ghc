#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native weak GC requires threaded tables-next-to-code RTS.
#endif

OFFSET(GEN_BYTES, sizeof(generation));
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(GEN_OLD_THREADS, generation, old_threads, StgTSO *);
FIELD(GEN_WEAK_LIST, generation, weak_ptr_list, StgWeak *);
FIELD(GEN_OLD_WEAK_LIST, generation, old_weak_ptr_list, StgWeak *);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_WEAK_HD, Capability, weak_ptr_list_hd, StgWeak *);
FIELD(CAP_WEAK_TL, Capability, weak_ptr_list_tl, StgWeak *);
FIELD(TASK_CAP, Task, cap, Capability *);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(WEAK_INFO, StgWeak, header.info, const StgInfoTable *);
FIELD(WEAK_CFINALIZERS, StgWeak, cfinalizers, StgClosure *);
FIELD(WEAK_KEY, StgWeak, key, StgClosure *);
FIELD(WEAK_VALUE, StgWeak, value, StgClosure *);
FIELD(WEAK_FINALIZER, StgWeak, finalizer, StgClosure *);
FIELD(WEAK_LINK, StgWeak, link, StgWeak *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(TYPE_WEAK_VALUE, WEAK);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
