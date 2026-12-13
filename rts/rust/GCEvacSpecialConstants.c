#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(TABLES_NEXT_TO_CODE)
#error Native special evacuation requires tables-next-to-code RTS.
#endif

OFFSET(GEN_BYTES, sizeof(generation));
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
#if defined(THREADED_RTS)
FIELD(GEN_SYNC, generation, sync, SpinLock);
#endif
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_TO, generation, to, generation *);
FIELD(GEN_LARGE_OBJECTS, generation, large_objects, bdescr *);
FIELD(GEN_SCAVENGED_LARGE, generation, scavenged_large_objects, bdescr *);
FIELD(GEN_N_SCAVENGED_LARGE, generation, n_scavenged_large_blocks, memcount);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(WS_TODO_LARGE_OBJECTS, gen_workspace, todo_large_objects, bdescr *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BDESC_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
#if defined(THREADED_RTS)
OFFSET(SPIN_LOCK, offsetof(SpinLock, lock));
#endif
OFFSET(INFO_SRT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, srt));
OFFSET(INFO_PTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.ptrs));
OFFSET(INFO_NPTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.nptrs));
OFFSET(HEADER_WORDS, sizeofW(StgClosure));
OFFSET(IND_WORDS, sizeofW(StgInd));
OFFSET(IND_INDIRECTEE, offsetof(StgInd, indirectee));
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(STATIC_BITS_VALUE, STATIC_BITS);
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_PINNED_VALUE, BF_PINNED);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(TYPE_THUNK_STATIC, THUNK_STATIC);
OFFSET(TYPE_FUN_STATIC, FUN_STATIC);
OFFSET(TYPE_IND_STATIC, IND_STATIC);
OFFSET(TYPE_CONSTR, CONSTR);
OFFSET(TYPE_CONSTR_0_1, CONSTR_0_1);
OFFSET(TYPE_CONSTR_0_2, CONSTR_0_2);
OFFSET(TYPE_CONSTR_1_0, CONSTR_1_0);
OFFSET(TYPE_CONSTR_1_1, CONSTR_1_1);
OFFSET(TYPE_CONSTR_2_0, CONSTR_2_0);
OFFSET(TYPE_CONSTR_NOCAF, CONSTR_NOCAF);
OFFSET(TYPE_BLACKHOLE, BLACKHOLE);
