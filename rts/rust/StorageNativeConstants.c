#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"

/* Measure storage fields for the selected native RTS way. */
OFFSET(GENERATION_BYTES, sizeof(generation));
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_TO, generation, to, generation *);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(GEN_OLD_THREADS, generation, old_threads, StgTSO *);
FIELD(GEN_LARGE_OBJECTS, generation, large_objects, bdescr *);
FIELD(GEN_LARGE_BLOCKS, generation, n_large_blocks, memcount);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(GEN_MARK, generation, mark, int);
FIELD(GEN_COMPACT, generation, compact, int);
#if defined(THREADED_RTS)
FIELD(GEN_SYNC_LOCK, generation, sync.lock, StgWord);
#endif
OFFSET(NURSERY_BYTES, sizeof(nursery));
FIELD(NURSERY_BLOCKS, nursery, blocks, bdescr *);
FIELD(NURSERY_N_BLOCKS, nursery, n_blocks, memcount);
OFFSET(BDESCR_BYTES, sizeof(bdescr));
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(CAP_PINNED_BLOCK, Capability, pinned_object_block, bdescr *);
FIELD(CAP_PINNED_BLOCKS, Capability, pinned_object_blocks, bdescr *);
FIELD(CAP_PINNED_EMPTY, Capability, pinned_object_empty, bdescr *);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_REG_CURRENT_ALLOC, Capability, r.rCurrentAlloc, bdescr *);
FIELD(CAP_REG_CURRENT_NURSERY, Capability, r.rCurrentNursery, bdescr *);
FIELD(CAP_REG_NURSERY, Capability, r.rNursery, nursery *);
FIELD(CAP_REG_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
#if defined(PROFILING)
FIELD(CAP_REG_CCCS, Capability, r.rCCCS, CostCentreStack *);
FIELD(CCS_MEM_ALLOC, CostCentreStack, mem_alloc, StgWord64);
OFFSET(PROF_HEADER_WORDS, sizeofW(StgProfHeader));
#endif
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(FLAGS_MIN_ALLOC, RTS_FLAGS, GcFlags.minAllocAreaSize, uint32_t);
FIELD(FLAGS_NURSERY_CHUNK, RTS_FLAGS, GcFlags.nurseryChunkSize, int32_t);
FIELD(FLAGS_LARGE_ALLOC, RTS_FLAGS, GcFlags.largeAllocLim, uint32_t);
FIELD(FLAGS_USE_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_COMPACT, RTS_FLAGS, GcFlags.compact, bool);
FIELD(FLAGS_SWEEP, RTS_FLAGS, GcFlags.sweep, bool);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(LARGE_THRESHOLD_WORDS, LARGE_OBJECT_THRESHOLD / sizeof(W_));
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_PINNED_VALUE, BF_PINNED);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
OFFSET(MAX_NUMA_NODES_VALUE, MAX_NUMA_NODES);
OFFSET(MUTEX_BYTES, sizeof(Mutex));
OFFSET(MUTEX_ALIGN, _Alignof(Mutex));
