#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native compact freeing requires threaded tables-next-to-code RTS.
#endif

OFFSET(COMPACT_BLOCK_BYTES, sizeof(StgCompactNFDataBlock));
FIELD(COMPACT_NEXT, StgCompactNFDataBlock, next, StgCompactNFDataBlock *);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
