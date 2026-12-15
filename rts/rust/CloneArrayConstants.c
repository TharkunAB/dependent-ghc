#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"

/* Measure clone-array fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(MUT_ARRAY_PTRS, StgMutArrPtrs, ptrs, StgWord);
FIELD(MUT_ARRAY_SIZE, StgMutArrPtrs, size, StgWord);
FIELD(SMALL_ARRAY_PTRS, StgSmallMutArrPtrs, ptrs, StgWord);
OFFSET(MUT_ARRAY_HEADER, sizeof(StgMutArrPtrs));
OFFSET(SMALL_ARRAY_HEADER, sizeof(StgSmallMutArrPtrs));
OFFSET(CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
TAG(SMALL_MUT_ARR_PTRS_FROZEN_CLEAN);
