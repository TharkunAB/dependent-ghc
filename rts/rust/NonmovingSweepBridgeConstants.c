#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving sweep publication requires threaded tables-next-to-code RTS.
#endif

FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(HEAP_FREE, struct NonmovingHeap, free, struct NonmovingSegment *);
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
FIELD(ALLOCATOR_ACTIVE, struct NonmovingAllocator, active, struct NonmovingSegment *);
FIELD(ALLOCATOR_FILLED, struct NonmovingAllocator, filled, struct NonmovingSegment *);
FIELD(SEGMENT_LINK, struct NonmovingSegment, link, struct NonmovingSegment *);
FIELD(BDESC_ALLOCATOR_IDX, bdescr, nonmoving_segment.allocator_idx, StgWord16);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(GEN_NO, generation, no, uint32_t);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_NONMOVING_SWEEPING_VALUE, BF_NONMOVING_SWEEPING);
