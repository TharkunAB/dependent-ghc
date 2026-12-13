#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/RtsToHsIface.h"
#include "rts/storage/GC.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(x86_64_HOST_ARCH)
#error Native closure object primops require x86-64 tables-next-to-code.
#endif

/* Measure closure object fields for the selected native RTS way. */
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(AP_N_ARGS, StgAP, n_args, StgHalfWord);
FIELD(AP_FUN, StgAP, fun, StgClosure *);
FIELD(ARR_BYTES, StgArrBytes, bytes, StgWord);
FIELD(MUT_ARRAY_PTRS, StgMutArrPtrs, ptrs, StgWord);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(HEADER_BYTES, sizeof(StgHeader));
OFFSET(AP_BYTES, sizeof(StgAP));
OFFSET(ARR_HEADER_BYTES, sizeof(StgArrBytes));
OFFSET(MUT_ARRAY_PAYLOAD, offsetof(StgMutArrPtrs, payload));
OFFSET(ARR_PAYLOAD, offsetof(StgArrBytes, payload));
OFFSET(INFO_STRUCT_BYTES, sizeof(StgInfoTable));
OFFSET(INFO_SRT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, srt));
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
