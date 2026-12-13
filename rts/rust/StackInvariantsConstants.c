#include "ClosureLayout.h"
#include "Threads.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(USE_INLINE_SRT_FIELD)
#error Native stack restoration requires inline-SRT tables next to code.
#endif

/* Measure return-frame and tuple-spill fields for the selected RTS way. */
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(INFO_LAYOUT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout));
OFFSET(RET_FUN_WORDS, sizeofW(StgRetFun));
OFFSET(RET_FUN_SIZE, offsetof(StgRetFun, size));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(TYPE_RET_FUN, RET_FUN);
OFFSET(TYPE_RET_BIG, RET_BIG);
OFFSET(TYPE_RET_BCO, RET_BCO);
OFFSET(TYPE_RET_SMALL, RET_SMALL);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
OFFSET(CTOI_SPILL_WORD, CTOI_OLD_TUPLE_SPILL_WORDS_OFFSET);
OFFSET(CTOI_TUPLE_INFO_WORD, CTOI_TUPLE_INFO_OFFSET);
