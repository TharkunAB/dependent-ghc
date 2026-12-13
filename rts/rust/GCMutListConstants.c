#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native mutable-list scanning requires threaded tables-next-to-code RTS.
#endif

FIELD(CAP_SAVED_MUT_LISTS, Capability, saved_mut_lists, bdescr **);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GEN_NO, generation, no, uint32_t);
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
FIELD(MUT_ARR_PTRS, StgMutArrPtrs, ptrs, StgWord);
OFFSET(MUT_ARR_PAYLOAD, offsetof(StgMutArrPtrs, payload));
OFFSET(MUT_ARR_CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
OFFSET(TYPE_MUT_ARR_PTRS_CLEAN, MUT_ARR_PTRS_CLEAN);
OFFSET(TYPE_MUT_ARR_PTRS_DIRTY, MUT_ARR_PTRS_DIRTY);
OFFSET(TYPE_SMALL_MUT_ARR_PTRS_CLEAN, SMALL_MUT_ARR_PTRS_CLEAN);
