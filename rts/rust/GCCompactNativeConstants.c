#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/CNF.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/Storage.h"


OFFSET(GEN_BYTES, sizeof(generation));
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
#if defined(THREADED_RTS)
FIELD(GEN_SYNC, generation, sync, SpinLock);
#endif
FIELD(GEN_TO, generation, to, generation *);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_COMPACT_OBJECTS, generation, compact_objects, bdescr *);
FIELD(GEN_LIVE_COMPACT_OBJECTS, generation, live_compact_objects, bdescr *);
FIELD(GEN_N_LIVE_COMPACT_BLOCKS, generation, n_live_compact_blocks, memcount);
FIELD(WS_TODO_LARGE_OBJECTS, gen_workspace, todo_large_objects, bdescr *);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(COMPACT_BLOCK_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
FIELD(COMPACT_TOTAL_WORDS, StgCompactNFData, totalW, StgWord);
FIELD(COMPACT_HASH, StgCompactNFData, hash, struct hashtable *);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
#if defined(THREADED_RTS)
OFFSET(SPIN_LOCK, offsetof(SpinLock, lock));
#endif
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
