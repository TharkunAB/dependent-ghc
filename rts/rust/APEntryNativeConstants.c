#include "ClosureLayout.h"
#include "rts/storage/FunTypes.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(x86_64_HOST_ARCH)
#error Native AP entry requires x86-64 tables-next-to-code.
#endif

/* Measure AP and function entry fields for the selected native RTS way. */
FIELD(AP_N_ARGS, StgAP, n_args, StgHalfWord);
FIELD(AP_FUN, StgAP, fun, StgClosure *);
OFFSET(AP_PAYLOAD, offsetof(StgAP, payload));
OFFSET(UPDATE_FRAME_BYTES, sizeof(StgUpdateFrame));
OFFSET(FUN_TYPE_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.fun_type));
OFFSET(FUN_SLOW_APPLY_BACK, sizeof(StgFunInfoTable) - offsetof(StgFunInfoTable, f.slow_apply_offset));
OFFSET(AP_TYPE, AP);
OFFSET(ARG_GEN_VALUE, ARG_GEN);
OFFSET(ARG_GEN_BIG_VALUE, ARG_GEN_BIG);
OFFSET(ARG_BCO_VALUE, ARG_BCO);
OFFSET(TAG_MASK_VALUE, TAG_MASK);
