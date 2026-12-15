#include "ClosureLayout.h"
#include "rts/storage/FunTypes.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(x86_64_HOST_ARCH)
#error Native function GC entry requires x86-64 tables-next-to-code.
#endif

/* Measure function info fields for the selected native RTS way. */
OFFSET(FUN_TYPE_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.fun_type));
OFFSET(FUN_BITMAP_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.b.bitmap));
OFFSET(FUN_SLOW_APPLY_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.slow_apply_offset));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(ARG_GEN_VALUE, ARG_GEN);
OFFSET(ARG_GEN_BIG_VALUE, ARG_GEN_BIG);
OFFSET(ARG_BCO_VALUE, ARG_BCO);
OFFSET(RET_FUN_TYPE, RET_FUN);
GHC_STATIC_ASSERT(sizeof(StgFunInfoTable) == 40 &&
                  sizeof(((StgFunInfoTable *)0)->f.b.bitmap_offset) == sizeof(int32_t),
                  "Native function GC entry reads signed info offsets");
