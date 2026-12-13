#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving segment preparation requires threaded tables-next-to-code RTS.
#endif

FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(HEAP_N_CAPS, struct NonmovingHeap, n_caps, uint32_t);
FIELD(HEAP_SWEEP_LIST, struct NonmovingHeap, sweep_list, struct NonmovingSegment *);
FIELD(ALLOCATOR_FILLED, struct NonmovingAllocator, filled, struct NonmovingSegment *);
FIELD(ALLOCATOR_SAVED_FILLED, struct NonmovingAllocator, saved_filled, struct NonmovingSegment *);
FIELD(CAP_CURRENT_SEGMENTS, Capability, current_segments, struct NonmovingSegment **);
FIELD(SEGMENT_LINK, struct NonmovingSegment, link, struct NonmovingSegment *);
FIELD(SEGMENT_NEXT_FREE, struct NonmovingSegment, next_free, nonmoving_block_idx);
FIELD(BDESC_NEXT_FREE_SNAP, bdescr, nonmoving_segment.next_free_snap, StgWord16);
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
