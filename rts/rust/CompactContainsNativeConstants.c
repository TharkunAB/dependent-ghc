#include "ClosureLayout.h"
#include "rts/storage/Block.h"
#include "rts/storage/HeapAlloc.h"

#if !defined(USE_LARGE_ADDRESS_SPACE)
#error Native compact containment requires the large heap address space.
#endif

/* Measure compact containment fields for the selected native RTS way. */
FIELD(HEAP_RANGE_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_RANGE_END, struct mblock_address_range, end, StgWord);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(COMPACT_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
