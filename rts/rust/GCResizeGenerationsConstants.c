#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native generation resizing requires threaded tables-next-to-code RTS.
#endif

FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(GEN_N_LARGE_BLOCKS, generation, n_large_blocks, memcount);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_MAX_BLOCKS, generation, max_blocks, memcount);
FIELD(GEN_MARK, generation, mark, int);
FIELD(GEN_COMPACT, generation, compact, int);
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(FLAGS_MIN_ALLOC, RTS_FLAGS, GcFlags.minAllocAreaSize, uint32_t);
FIELD(FLAGS_MIN_OLD, RTS_FLAGS, GcFlags.minOldGenSize, uint32_t);
FIELD(FLAGS_HEAP_SUGGESTION, RTS_FLAGS, GcFlags.heapSizeSuggestion, uint32_t);
FIELD(FLAGS_HEAP_SUGGESTION_AUTO, RTS_FLAGS, GcFlags.heapSizeSuggestionAuto, bool);
FIELD(FLAGS_OLD_FACTOR, RTS_FLAGS, GcFlags.oldGenFactor, double);
FIELD(FLAGS_PC_FREE, RTS_FLAGS, GcFlags.pcFreeHeap, double);
FIELD(FLAGS_COMPACT_THRESHOLD, RTS_FLAGS, GcFlags.compactThreshold, double);
FIELD(FLAGS_COMPACT, RTS_FLAGS, GcFlags.compact, bool);
FIELD(FLAGS_SWEEP, RTS_FLAGS, GcFlags.sweep, bool);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
