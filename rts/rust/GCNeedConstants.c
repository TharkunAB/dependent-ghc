#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"

OFFSET(GEN_BYTES, sizeof(generation));
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(GEN_N_LARGE_BLOCKS, generation, n_large_blocks, memcount);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_MAX_BLOCKS, generation, max_blocks, memcount);
FIELD(GEN_MARK, generation, mark, int);
FIELD(GEN_COMPACT, generation, compact, int);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
