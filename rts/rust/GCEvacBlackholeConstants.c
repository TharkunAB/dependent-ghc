#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native blackhole evacuation requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(BDESC_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(HEAP_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_END, struct mblock_address_range, end, StgWord);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(IND_WORDS, sizeofW(StgInd));
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(TYPE_BLACKHOLE, BLACKHOLE);
