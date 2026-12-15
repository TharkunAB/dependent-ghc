#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/GCThread.h"
#include "rts/storage/GC.h"
#include "rts/storage/Block.h"

/* Measure statistics inputs for each native RTS way. */
FIELD(FLAGS_GIVE_STATS, RTS_FLAGS, GcFlags.giveStats, uint32_t);
FIELD(FLAGS_STATS_FILE, RTS_FLAGS, GcFlags.statsFile, FILE *);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_RING_BELL, RTS_FLAGS, GcFlags.ringBell, bool);
FIELD(FLAGS_HEAP_PROFILE, RTS_FLAGS, ProfFlags.doHeapProfile, uint32_t);
FIELD(CONFIG_GC_DONE_HOOK, RtsConfig, gcDoneHook, void *);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(GCT_GC_START_CPU, gc_thread, gc_start_cpu, Time);
FIELD(GCT_GC_SYNC_START_ELAPSED, gc_thread, gc_sync_start_elapsed, Time);
FIELD(GCT_GC_START_ELAPSED, gc_thread, gc_start_elapsed, Time);
FIELD(GCT_GC_START_FAULTS, gc_thread, gc_start_faults, W_);
FIELD(GEN_LARGE_WORDS, generation, n_large_words, memcount);
FIELD(GEN_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
OFFSET(GENERATION_BYTES, sizeof(generation));
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCKS_PER_MBLOCK, BLOCKS_PER_MBLOCK);
OFFSET(NO_GC_STATS_VALUE, NO_GC_STATS);
OFFSET(COLLECT_GC_STATS_VALUE, COLLECT_GC_STATS);
OFFSET(VERBOSE_GC_STATS_VALUE, VERBOSE_GC_STATS);
