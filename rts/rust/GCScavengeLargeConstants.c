#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(TABLES_NEXT_TO_CODE)
#error Native large-object scanning requires tables-next-to-code RTS.
#endif

FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_SCANNED, gc_thread, scanned, StgWord);
FIELD(WS_GEN, gen_workspace, gen, generation *);
FIELD(WS_TODO_LARGE, gen_workspace, todo_large_objects, bdescr *);
#if defined(THREADED_RTS)
FIELD(GEN_SYNC, generation, sync, SpinLock);
#endif
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_SCAVENGED_LARGE, generation, scavenged_large_objects, bdescr *);
FIELD(GEN_N_SCAVENGED_LARGE, generation, n_scavenged_large_blocks, memcount);
FIELD(GEN_LIVE_COMPACT, generation, live_compact_objects, bdescr *);
FIELD(GEN_N_LIVE_COMPACT, generation, n_live_compact_blocks, memcount);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(COMPACT_BLOCK_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
FIELD(COMPACT_TOTAL_W, StgCompactNFData, totalW, StgWord);
#if defined(THREADED_RTS)
OFFSET(SPIN_LOCK, offsetof(SpinLock, lock));
#endif
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
OFFSET(BLOCK_SIZE_WORDS, BLOCK_SIZE_W);
OFFSET(INFO_TABLE_BYTES, sizeof(StgInfoTable));
