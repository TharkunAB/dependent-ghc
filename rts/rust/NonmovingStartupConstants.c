#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving startup requires threaded tables-next-to-code RTS.
#endif

FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_DENSE_COUNT, RTS_FLAGS, GcFlags.nonmovingDenseAllocatorCount, uint16_t);
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(HEAP_FREE, struct NonmovingHeap, free, struct NonmovingSegment *);
FIELD(ALLOCATOR_FILLED, struct NonmovingAllocator, filled, struct NonmovingSegment *);
FIELD(ALLOCATOR_SAVED_FILLED, struct NonmovingAllocator, saved_filled, struct NonmovingSegment *);
FIELD(ALLOCATOR_ACTIVE, struct NonmovingAllocator, active, struct NonmovingSegment *);
FIELD(ALLOCATOR_BLOCK_SIZE, struct NonmovingAllocator, block_size, StgWord16);
FIELD(ALLOCATOR_BLOCK_COUNT, struct NonmovingAllocator, block_count, StgWord16);
FIELD(ALLOCATOR_DIVISION, struct NonmovingAllocator, block_division_constant, StgWord32);
FIELD(CAP_CURRENT_SEGMENTS, Capability, current_segments, struct NonmovingSegment **);
FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BDESC_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_SCAN, bdescr, u.scan, StgPtr);
FIELD(BDESC_NEXT_FREE_SNAP, bdescr, nonmoving_segment.next_free_snap, StgWord16);
FIELD(BDESC_ALLOCATOR_IDX, bdescr, nonmoving_segment.allocator_idx, StgWord16);
FIELD(SEGMENT_LINK, struct NonmovingSegment, link, struct NonmovingSegment *);
FIELD(SEGMENT_TODO_LINK, struct NonmovingSegment, todo_link, struct NonmovingSegment *);
FIELD(SEGMENT_NEXT_FREE, struct NonmovingSegment, next_free, nonmoving_block_idx);
#if defined(TRACK_SEGMENT_STATE)
FIELD(SEGMENT_STATE, struct NonmovingSegment, state, enum NonmovingSegmentState);
OFFSET(SEGMENT_STATE_CURRENT, CURRENT);
OFFSET(SEGMENT_STATE_FILLED, FILLED);
#endif
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
OFFSET(SEGMENT_HEADER_BYTES, sizeof(struct NonmovingSegment));
OFFSET(SEGMENT_BITMAP, offsetof(struct NonmovingSegment, bitmap));
OFFSET(SEGMENT_BYTES, NONMOVING_SEGMENT_SIZE);
OFFSET(SEGMENT_BLOCKS, NONMOVING_SEGMENT_BLOCKS);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BDESCR_BYTES, sizeof(bdescr));
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(WORD_BYTES, sizeof(StgWord));
