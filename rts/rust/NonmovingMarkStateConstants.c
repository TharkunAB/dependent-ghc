#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving mark state requires threaded tables-next-to-code RTS.
#endif

OFFSET(HEAP_BYTES, sizeof(struct NonmovingHeap));
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
FIELD(ALLOCATOR_BLOCK_SIZE, struct NonmovingAllocator, block_size, StgWord16);
FIELD(ALLOCATOR_BLOCK_COUNT, struct NonmovingAllocator, block_count, StgWord16);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BDESC_ALLOCATOR_IDX, bdescr, nonmoving_segment.allocator_idx, StgWord16);
OFFSET(SEGMENT_MASK_VALUE, NONMOVING_SEGMENT_MASK);
OFFSET(SEGMENT_BITMAP, offsetof(struct NonmovingSegment, bitmap));
OFFSET(SEGMENT_HEADER_BYTES, sizeof(struct NonmovingSegment));
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_NONMOVING_SWEEPING_VALUE, BF_NONMOVING_SWEEPING);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
