#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"

/* Measure compact primop fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(COMPACT_TOTAL_WORDS, StgCompactNFData, totalW, StgWord);
FIELD(COMPACT_HP, StgCompactNFData, hp, StgPtr);
FIELD(COMPACT_NURSERY, StgCompactNFData, nursery, StgCompactNFDataBlock *);
FIELD(COMPACT_BLOCK_NEXT, StgCompactNFDataBlock, next, StgCompactNFDataBlock *);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(COMPACT_BLOCK_BYTES, sizeof(StgCompactNFDataBlock));
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
