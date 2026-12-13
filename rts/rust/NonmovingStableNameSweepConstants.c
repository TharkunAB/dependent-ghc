#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving stable-name sweep requires threaded tables-next-to-code RTS.
#endif

FIELD(HEAP_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_END, struct mblock_address_range, end, StgWord);
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_ALLOCATOR_IDX, bdescr, nonmoving_segment.allocator_idx, StgWord16);
FIELD(BDESC_NEXT_FREE_SNAP, bdescr, nonmoving_segment.next_free_snap, StgWord16);
FIELD(ALLOCATOR_BLOCK_COUNT, struct NonmovingAllocator, block_count, StgWord16);
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
OFFSET(SEGMENT_MASK_VALUE, NONMOVING_SEGMENT_MASK);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(BF_NONMOVING_SWEEPING_VALUE, BF_NONMOVING_SWEEPING);
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
