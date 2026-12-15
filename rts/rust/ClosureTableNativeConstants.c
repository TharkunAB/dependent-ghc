#include "ClosureLayout.h"
#include "ClosureTable.h"

/* Measure closure-table fields for the selected RTS way. */
FIELD(TABLE_ARR, ClosureTable, arr, StgMutArrPtrs *);
FIELD(TABLE_FREE, ClosureTable, free, StgArrBytes *);
FIELD(TABLE_FREE_HD, ClosureTable, free_hd, int);
FIELD(TABLE_ELEMS, ClosureTable, elems, int);
FIELD(TABLE_CAPACITY, ClosureTable, capacity, int);
FIELD(TABLE_COMPACT, ClosureTable, compact, enum ClosureTableMode);
FIELD(ARRAY_PAYLOAD, StgMutArrPtrs, payload[0], StgClosure *);
FIELD(ARRAY_INFO, StgMutArrPtrs, header.info, const StgInfoTable *);
FIELD(BYTES_PAYLOAD, StgArrBytes, payload[0], StgWord);
OFFSET(CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
GHC_STATIC_ASSERT(offsetof(StgMutArrPtrs, payload) - offsetof(StgArrBytes, payload)
                  == sizeof(StgWord), "Rust closure-table links use the byte-array payload");
