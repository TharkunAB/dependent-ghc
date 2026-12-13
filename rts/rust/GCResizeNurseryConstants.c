#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nursery resizing requires threaded tables-next-to-code RTS.
#endif

OFFSET(NURSERY_BYTES, sizeof(nursery));
FIELD(NURSERY_BLOCKS, nursery, blocks, bdescr *);
FIELD(NURSERY_N_BLOCKS, nursery, n_blocks, memcount);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(FLAGS_MIN_ALLOC, RTS_FLAGS, GcFlags.minAllocAreaSize, uint32_t);
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(FLAGS_OLD_FACTOR, RTS_FLAGS, GcFlags.oldGenFactor, double);
FIELD(FLAGS_PC_FREE, RTS_FLAGS, GcFlags.pcFreeHeap, double);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_SUGGESTION, RTS_FLAGS, GcFlags.heapSizeSuggestion, uint32_t);
FIELD(FLAGS_NURSERY_CHUNK, RTS_FLAGS, GcFlags.nurseryChunkSize, int32_t);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
