#include "ClosureLayout.h"

/* Measure array headers for the selected RTS way. */
OFFSET(ARRAY_BYTES_HEADER, sizeof(StgArrBytes));
OFFSET(MUT_ARRAY_HEADER, sizeof(StgMutArrPtrs));
OFFSET(SMALL_MUT_ARRAY_HEADER, sizeof(StgSmallMutArrPtrs));
OFFSET(CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
