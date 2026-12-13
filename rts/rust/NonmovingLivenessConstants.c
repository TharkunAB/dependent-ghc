#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving liveness requires threaded tables-next-to-code RTS.
#endif

FIELD(HEAP_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_END, struct mblock_address_range, end, StgWord);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_SEGMENT_INFO, bdescr, nonmoving_segment, struct NonmovingSegmentInfo);
FIELD(HEAP_ALLOCATORS, struct NonmovingHeap, allocators, struct NonmovingAllocator *);
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
