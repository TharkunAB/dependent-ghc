#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"
#include "rts/storage/HeapAlloc.h"

#if !defined(USE_LARGE_ADDRESS_SPACE)
#error Native compact fixup requires the large heap address space.
#endif

/* Measure compact fixup fields for the selected native RTS way. */
FIELD(HEAP_RANGE_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_RANGE_END, struct mblock_address_range, end, StgWord);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(COMPACT_TOTAL_WORDS, StgCompactNFData, totalW, StgWord);
FIELD(COMPACT_HP, StgCompactNFData, hp, StgPtr);
FIELD(COMPACT_HP_LIM, StgCompactNFData, hpLim, StgPtr);
FIELD(COMPACT_NURSERY, StgCompactNFData, nursery, StgCompactNFDataBlock *);
FIELD(COMPACT_LAST, StgCompactNFData, last, StgCompactNFDataBlock *);
FIELD(COMPACT_BLOCK_SELF, StgCompactNFDataBlock, self, StgCompactNFDataBlock *);
FIELD(COMPACT_BLOCK_OWNER, StgCompactNFDataBlock, owner, StgCompactNFData *);
FIELD(COMPACT_BLOCK_NEXT, StgCompactNFDataBlock, next, StgCompactNFDataBlock *);
FIELD(GEN_COMPACT_OBJECTS, generation, compact_objects, bdescr *);
FIELD(GEN_N_COMPACT_BLOCKS, generation, n_compact_blocks, memcount);
FIELD(GEN_IMPORT_BLOCKS, generation, compact_blocks_in_import, bdescr *);
FIELD(GEN_N_IMPORT_BLOCKS, generation, n_compact_blocks_in_import, memcount);
FIELD(ARR_BYTES, StgArrBytes, bytes, StgWord);
FIELD(MUT_ARRAY_PTRS, StgMutArrPtrs, ptrs, StgWord);
FIELD(MUT_ARRAY_SIZE, StgMutArrPtrs, size, StgWord);
FIELD(SMALL_ARRAY_PTRS, StgSmallMutArrPtrs, ptrs, StgWord);
OFFSET(COMPACT_BYTES, sizeof(StgCompactNFData));
OFFSET(COMPACT_BLOCK_BYTES, sizeof(StgCompactNFDataBlock));
OFFSET(HEADER_BYTES, sizeof(StgHeader));
OFFSET(ARR_HEADER_BYTES, sizeof(StgArrBytes));
OFFSET(MUT_ARRAY_HEADER_BYTES, sizeof(StgMutArrPtrs));
OFFSET(SMALL_ARRAY_HEADER_BYTES, sizeof(StgSmallMutArrPtrs));
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(INFO_PTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.ptrs));
OFFSET(INFO_NPTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.nptrs));
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(CONSTR, CONSTR);
OFFSET(CONSTR_1_0, CONSTR_1_0);
OFFSET(CONSTR_0_1, CONSTR_0_1);
OFFSET(CONSTR_2_0, CONSTR_2_0);
OFFSET(CONSTR_1_1, CONSTR_1_1);
OFFSET(CONSTR_0_2, CONSTR_0_2);
OFFSET(CONSTR_NOCAF, CONSTR_NOCAF);
OFFSET(PRIM, PRIM);
OFFSET(ARR_WORDS, ARR_WORDS);
OFFSET(MUT_ARR_PTRS_FROZEN_CLEAN, MUT_ARR_PTRS_FROZEN_CLEAN);
OFFSET(MUT_ARR_PTRS_FROZEN_DIRTY, MUT_ARR_PTRS_FROZEN_DIRTY);
OFFSET(SMALL_MUT_ARR_PTRS_FROZEN_CLEAN, SMALL_MUT_ARR_PTRS_FROZEN_CLEAN);
OFFSET(SMALL_MUT_ARR_PTRS_FROZEN_DIRTY, SMALL_MUT_ARR_PTRS_FROZEN_DIRTY);
OFFSET(COMPACT_NFDATA, COMPACT_NFDATA);
#if defined(DEBUG)
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
OFFSET(BF_COMPACT_VALUE, BF_COMPACT);
FIELD(FLAGS_DEBUG_SANITY, RTS_FLAGS, DebugFlags.sanity, bool);
#endif
