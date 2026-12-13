#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/NonMovingMark.h"
#include "rts/storage/FunTypes.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE) || !defined(USE_INLINE_SRT_FIELD)
#error Native remembered-set thunk traversal requires x86-64 inline SRT tables.
#endif

FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(THUNK_INFO_BYTES, sizeof(StgThunkInfoTable));
FIELD(THUNK_INFO_TYPE, StgThunkInfoTable, i.type, StgHalfWord);
FIELD(THUNK_INFO_PTRS, StgThunkInfoTable, i.layout.payload.ptrs, StgHalfWord);
FIELD(THUNK_INFO_SRT, StgThunkInfoTable, i.srt, StgSRTField);
FIELD(THUNK_INFO_PTR, StgThunk, header.info, const StgInfoTable *);
OFFSET(THUNK_PAYLOAD, offsetof(StgThunk, payload));
OFFSET(SELECTOR_SELECTEE, offsetof(StgSelector, selectee));
OFFSET(AP_FUN, offsetof(StgAP, fun));
OFFSET(AP_N_ARGS, offsetof(StgAP, n_args));
OFFSET(AP_PAYLOAD, offsetof(StgAP, payload));
OFFSET(IND_INDIRECTEE, offsetof(StgInd, indirectee));
OFFSET(FUN_INFO_BYTES, sizeof(StgFunInfoTable));
FIELD(FUN_TYPE, StgFunInfoTable, f.fun_type, StgHalfWord);
OFFSET(FUN_BITMAP, offsetof(StgFunInfoTable, f.b.bitmap));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(BITMAP_BITS_SHIFT_VALUE, BITMAP_BITS_SHIFT);
OFFSET(ARG_GEN_VALUE, ARG_GEN);
OFFSET(ARG_GEN_BIG_VALUE, ARG_GEN_BIG);
OFFSET(ARG_BCO_VALUE, ARG_BCO);
OFFSET(ARG_BITMAP_TABLE_LEN, ARG_PPPPPPPP + 1);
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(TYPE_THUNK, THUNK);
OFFSET(TYPE_THUNK_1_0, THUNK_1_0);
OFFSET(TYPE_THUNK_0_1, THUNK_0_1);
OFFSET(TYPE_THUNK_2_0, THUNK_2_0);
OFFSET(TYPE_THUNK_1_1, THUNK_1_1);
OFFSET(TYPE_THUNK_0_2, THUNK_0_2);
OFFSET(TYPE_THUNK_SELECTOR, THUNK_SELECTOR);
OFFSET(TYPE_AP, AP);
OFFSET(TYPE_BLACKHOLE, BLACKHOLE);
OFFSET(TYPE_IND, IND);
OFFSET(TYPE_WHITEHOLE, WHITEHOLE);
