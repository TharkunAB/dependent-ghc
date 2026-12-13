#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving segment scavenging requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(WS_TODO_SEG, gen_workspace, todo_seg, struct NonmovingSegment *);
FIELD(SEGMENT_TODO_LINK, struct NonmovingSegment, todo_link, struct NonmovingSegment *);
FIELD(SEGMENT_NEXT_FREE, struct NonmovingSegment, next_free, nonmoving_block_idx);
OFFSET(SEGMENT_BITMAP, offsetof(struct NonmovingSegment, bitmap));
OFFSET(SEGMENT_HEADER_BYTES, sizeof(struct NonmovingSegment));
FIELD(BDESC_SCAN, bdescr, u.scan, StgPtr);
FIELD(BDESC_ALLOCATOR_IDX, bdescr, nonmoving_segment.allocator_idx, StgWord16);
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
OFFSET(ALLOCATOR_BYTES, sizeof(struct NonmovingAllocator));
FIELD(ALLOCATOR_BLOCK_SIZE, struct NonmovingAllocator, block_size, StgWord16);
FIELD(ALLOCATOR_BLOCK_COUNT, struct NonmovingAllocator, block_count, StgWord16);
FIELD(GEN_NO, generation, no, uint32_t);
OFFSET(END_NONMOVING_TODO_VALUE, 1);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
