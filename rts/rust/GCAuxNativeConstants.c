#include "ClosureLayout.h"
#include "sm/CNF.h"
#include "sm/Storage.h"
#include "rts/storage/Block.h"
#include "rts/storage/HeapAlloc.h"

/* Check the native heap layout used by the Rust liveness helper. */
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(COMPACT_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
OFFSET(CAF_PAYLOAD, offsetof(StgIndStatic, indirectee));
OFFSET(HEAP_RANGE_BYTES, sizeof(struct mblock_address_range));
FIELD(HEAP_RANGE_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_RANGE_END, struct mblock_address_range, end, StgWord);
GHC_STATIC_ASSERT(MBLOCK_SHIFT == 20 && BLOCK_SHIFT == 12 && BDESCR_SHIFT == 6,
                  "Rust liveness uses the native megablock layout");
GHC_STATIC_ASSERT(offsetof(bdescr, start) == 0 &&
                  offsetof(bdescr, u.bitmap) == 24 &&
                  offsetof(bdescr, flags) == 46,
                  "Rust liveness reads native block descriptors");
GHC_STATIC_ASSERT(offsetof(StgInfoTable, type) + 8 == sizeof(StgInfoTable) &&
                  offsetof(StgInd, indirectee) == 8,
                  "Rust liveness reads native info tables and indirections");
GHC_STATIC_ASSERT(TAG_MASK == 7 && BF_EVACUATED == 1 && BF_LARGE == 2 &&
                  BF_MARKED == 8 && BF_COMPACT == 512 && BF_NONMOVING == 1024,
                  "Rust liveness uses native tags and block flags");
