#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/ClosureMacros.h"
#include "rts/storage/InfoTables.h"
#include "Threads.h"

/* Measure synchronous exception stack fields for this RTS way. */
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(UPDATEE, StgUpdateFrame, updatee, StgClosure *);
FIELD(THUNK_INFO, StgThunk, header.info, const StgInfoTable *);
FIELD(THUNK_EXCEPTION, StgThunk, payload[0], StgClosure *);
OFFSET(THUNK_WORDS, sizeofW(StgThunk));
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(RET_TYPE_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.type));
OFFSET(RET_LAYOUT_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.layout.bitmap));
OFFSET(RET_FUN_SIZE, offsetof(StgRetFun, size));
OFFSET(RET_FUN_HEADER_WORDS, sizeofW(StgRetFun));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap[0]));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(CTOI_SPILL_WORD, CTOI_OLD_TUPLE_SPILL_WORDS_OFFSET);
OFFSET(UPDATE_FRAME_TYPE, UPDATE_FRAME);
OFFSET(UNDERFLOW_FRAME_TYPE, UNDERFLOW_FRAME);
OFFSET(STOP_FRAME_TYPE, STOP_FRAME);
OFFSET(CATCH_FRAME_TYPE, CATCH_FRAME);
OFFSET(ATOM_FRAME_TYPE, ATOMICALLY_FRAME);
OFFSET(CATCH_STM_FRAME_TYPE, CATCH_STM_FRAME);
OFFSET(CATCH_RETRY_FRAME_TYPE, CATCH_RETRY_FRAME);
OFFSET(RET_FUN_FRAME_TYPE, RET_FUN);
OFFSET(RET_BIG_FRAME_TYPE, RET_BIG);
OFFSET(RET_BCO_FRAME_TYPE, RET_BCO);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
