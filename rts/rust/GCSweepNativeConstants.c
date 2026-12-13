#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native moving sweep requires threaded tables-next-to-code RTS.
#endif

FIELD(GEN_OLD_BLOCKS, generation, old_blocks, bdescr *);
FIELD(GEN_N_OLD_BLOCKS, generation, n_old_blocks, memcount);
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BITMAP, bdescr, u.bitmap, StgWord *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
OFFSET(BF_FRAGMENTED_VALUE, BF_FRAGMENTED);
OFFSET(BF_SWEPT_VALUE, BF_SWEPT);
