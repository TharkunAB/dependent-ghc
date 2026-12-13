#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native GC memory return requires threaded tables-next-to-code RTS.
#endif

OFFSET(GC_CONFIG_SIZE, sizeof(struct GcConfig));
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
FIELD(GEN_N_LARGE_WORDS, generation, n_large_words, memcount);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_COMPACT, generation, compact, int);
OFFSET(NURSERY_BYTES, sizeof(nursery));
FIELD(NURSERY_N_BLOCKS, nursery, n_blocks, memcount);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_MIN_OLD, RTS_FLAGS, GcFlags.minOldGenSize, uint32_t);
FIELD(FLAGS_LARGE_ALLOC_LIM, RTS_FLAGS, GcFlags.largeAllocLim, uint32_t);
FIELD(FLAGS_OLD_FACTOR, RTS_FLAGS, GcFlags.oldGenFactor, double);
FIELD(FLAGS_RETURN_DECAY, RTS_FLAGS, GcFlags.returnDecayFactor, double);
FIELD(FLAGS_HEAP_SUGGESTION, RTS_FLAGS, GcFlags.heapSizeSuggestion, uint32_t);
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
