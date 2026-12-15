#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"
#include "rts/storage/HeapAlloc.h"
#include "sm/ShouldCompact.h"

#if !defined(USE_LARGE_ADDRESS_SPACE)
#error Native compact allocation requires the large heap address space.
#endif

/* Measure compact allocation fields for the selected native RTS way. */
FIELD(HEAP_RANGE_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_RANGE_END, struct mblock_address_range, end, StgWord);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_COMPACT_OBJECTS, generation, compact_objects, bdescr *);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_IMPORT_BLOCKS, generation, compact_blocks_in_import, bdescr *);
FIELD(GEN_N_IMPORT_BLOCKS, generation, n_compact_blocks_in_import, memcount);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(COMPACT_TOTAL_WORDS, StgCompactNFData, totalW, StgWord);
FIELD(COMPACT_AUTO_BLOCK_WORDS, StgCompactNFData, autoBlockW, StgWord);
FIELD(COMPACT_HP, StgCompactNFData, hp, StgPtr);
FIELD(COMPACT_HP_LIM, StgCompactNFData, hpLim, StgPtr);
FIELD(COMPACT_NURSERY, StgCompactNFData, nursery, StgCompactNFDataBlock *);
FIELD(COMPACT_LAST, StgCompactNFData, last, StgCompactNFDataBlock *);
FIELD(COMPACT_HASH, StgCompactNFData, hash, struct hashtable *);
FIELD(COMPACT_LINK, StgCompactNFData, link, StgCompactNFData *);
FIELD(COMPACT_BLOCK_SELF, StgCompactNFDataBlock, self, StgCompactNFDataBlock *);
FIELD(COMPACT_BLOCK_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
FIELD(COMPACT_BLOCK_NEXT, StgCompactNFDataBlock, next, StgCompactNFDataBlock *);
FIELD(FLAGS_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
OFFSET(COMPACT_BYTES, sizeof(StgCompactNFData));
OFFSET(COMPACT_BLOCK_BYTES, sizeof(StgCompactNFDataBlock));
OFFSET(BDESCR_BYTES, sizeof(bdescr));
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
OFFSET(BF_PINNED_VALUE, BF_PINNED);
OFFSET(SHOULD_STATIC, SHOULDCOMPACT_STATIC);
OFFSET(SHOULD_IN_CNF, SHOULDCOMPACT_IN_CNF);
OFFSET(SHOULD_NOT_IN_CNF, SHOULDCOMPACT_NOTIN_CNF);
OFFSET(SHOULD_PINNED, SHOULDCOMPACT_PINNED);
