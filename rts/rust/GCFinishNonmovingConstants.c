#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/NonMoving.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving finish requires threaded tables-next-to-code RTS.
#endif

OFFSET(GC_CONFIG_SIZE, sizeof(struct GcConfig));
OFFSET(MARK_QUEUE_SIZE, sizeof(MarkQueue));
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(HEAP_N_CAPS, struct NonmovingHeap, n_caps, uint32_t);
FIELD(HEAP_SWEEP_LIST, struct NonmovingHeap, sweep_list, struct NonmovingSegment *);
FIELD(GEN_LARGE_OBJECTS, generation, large_objects, bdescr *);
FIELD(GEN_N_LARGE_BLOCKS, generation, n_large_blocks, memcount);
FIELD(GEN_N_LARGE_WORDS, generation, n_large_words, memcount);
FIELD(GEN_COMPACT_OBJECTS, generation, compact_objects, bdescr *);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(COMPACT_BLOCK_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
OFFSET(BF_NONMOVING_SWEEPING_VALUE, BF_NONMOVING_SWEEPING);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(STATIC_FLAG_A_VALUE, STATIC_FLAG_A);
OFFSET(STATIC_FLAG_B_VALUE, STATIC_FLAG_B);
