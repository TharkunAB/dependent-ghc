#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "rts/storage/FunTypes.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native function argument scanning requires threaded tables-next-to-code RTS.
#endif

OFFSET(FUN_TYPE_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.fun_type));
OFFSET(FUN_BITMAP_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.b.bitmap));
OFFSET(PAP_FUN, offsetof(StgPAP, fun));
OFFSET(PAP_N_ARGS, offsetof(StgPAP, n_args));
OFFSET(PAP_PAYLOAD, offsetof(StgPAP, payload));
OFFSET(AP_FUN, offsetof(StgAP, fun));
OFFSET(AP_N_ARGS, offsetof(StgAP, n_args));
OFFSET(AP_PAYLOAD, offsetof(StgAP, payload));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(BITMAP_BITS_SHIFT_VALUE, BITMAP_BITS_SHIFT);
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(ARG_GEN_VALUE, ARG_GEN);
OFFSET(ARG_GEN_BIG_VALUE, ARG_GEN_BIG);
OFFSET(ARG_BCO_VALUE, ARG_BCO);
OFFSET(ARG_BITMAP_TABLE_LEN, ARG_PPPPPPPP + 1);
OFFSET(TYPE_PAP, PAP);
OFFSET(TYPE_AP, AP);
