#include "ClosureLayout.h"
#include "Capability.h"

/* Measure pointer-array fields for the selected RTS way. */
FIELD(ARRAY_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(MUT_ARRAY_PTRS, StgMutArrPtrs, ptrs, StgWord);
FIELD(SMALL_ARRAY_PTRS, StgSmallMutArrPtrs, ptrs, StgWord);
OFFSET(MUT_ARRAY_HEADER, sizeof(StgMutArrPtrs));
OFFSET(SMALL_ARRAY_HEADER, sizeof(StgSmallMutArrPtrs));
OFFSET(CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
