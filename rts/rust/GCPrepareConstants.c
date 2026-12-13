#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS)
#error Native GC preparation requires the threaded RTS.
#endif

FIELD(CAP_PINNED, Capability, pinned_object_blocks, bdescr *);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(GCT_CAP, gc_thread, cap, Capability *);
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(GCT_SCAVENGED_STATIC_OBJECTS, gc_thread, scavenged_static_objects, StgClosure *);
FIELD(GCT_SCAN_BD, gc_thread, scan_bd, bdescr *);
FIELD(GCT_MUT_LISTS, gc_thread, mut_lists, bdescr **);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_SELECTOR_DEPTH, gc_thread, thunk_selector_depth, StgWord);
FIELD(GCT_COPIED, gc_thread, copied, StgWord);
FIELD(GCT_SCANNED, gc_thread, scanned, StgWord);
FIELD(GCT_ANY_WORK, gc_thread, any_work, StgWord);
FIELD(GCT_SCAV_FIND_WORK, gc_thread, scav_find_work, StgWord);
FIELD(GCT_MAX_TODO_OVERFLOW, gc_thread, max_n_todo_overflow, StgWord);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_MARK, generation, mark, int);
FIELD(GEN_LARGE_OBJECTS, generation, large_objects, bdescr *);
FIELD(GEN_N_LARGE_WORDS, generation, n_large_words, memcount);
FIELD(GEN_N_LARGE_BLOCKS, generation, n_large_blocks, memcount);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
