#include "ClosureLayout.h"
#include "Capability.h"
#include "STM.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE) || !defined(USE_INLINE_SRT_FIELD)
#error Native remembered-set stack scanning requires threaded 64-bit inline-SRT tables.
#endif

FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, struct MessageThrowTo_ *);
FIELD(TSO_BQ, StgTSO, bq, StgBlockingQueue *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_LABEL, StgTSO, label, StgArrBytes *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(TSO_BLOCK_INFO, StgTSO, block_info.closure, StgClosure *);
FIELD(INCALL_TSO, InCall, tso, StgTSO *);
FIELD(TREC_CURRENT_CHUNK, StgTRecHeader, current_chunk, StgTRecChunk *);
FIELD(TREC_ENCLOSING, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(CHUNK_PREV, StgTRecChunk, prev_chunk, StgTRecChunk *);
FIELD(CHUNK_NEXT_IDX, StgTRecChunk, next_entry_idx, StgWord);
OFFSET(CHUNK_ENTRIES, offsetof(StgTRecChunk, entries));
OFFSET(TREC_ENTRY_BYTES, sizeof(TRecEntry));
FIELD(ENTRY_TVAR, TRecEntry, tvar, StgTVar *);
FIELD(ENTRY_EXPECTED, TRecEntry, expected_value, StgClosure *);
FIELD(ENTRY_NEW, TRecEntry, new_value, StgClosure *);
OFFSET(TREC_MAX, TREC_CHUNK_NUM_ENTRIES);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_MARKING, StgStack, marking, StgWord8);
OFFSET(STACK_PAYLOAD, offsetof(StgStack, stack));
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(INFO_LAYOUT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout));
OFFSET(INFO_SRT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, srt));
OFFSET(UPDATE_WORDS, sizeofW(StgUpdateFrame));
OFFSET(UPDATE_UPDATEE, offsetof(StgUpdateFrame, updatee));
OFFSET(RET_FUN_FUN, offsetof(StgRetFun, fun));
OFFSET(RET_FUN_SIZE, offsetof(StgRetFun, size));
OFFSET(RET_FUN_PAYLOAD, offsetof(StgRetFun, payload));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(BITMAP_BITS_SHIFT_VALUE, BITMAP_BITS_SHIFT);
OFFSET(BLOCK_INFO_CLOSURE_MASK_VALUE, 24);
OFFSET(TYPE_UPDATE_FRAME, UPDATE_FRAME);
OFFSET(TYPE_CATCH_STM_FRAME, CATCH_STM_FRAME);
OFFSET(TYPE_CATCH_RETRY_FRAME, CATCH_RETRY_FRAME);
OFFSET(TYPE_ATOMICALLY_FRAME, ATOMICALLY_FRAME);
OFFSET(TYPE_UNDERFLOW_FRAME, UNDERFLOW_FRAME);
OFFSET(TYPE_STOP_FRAME, STOP_FRAME);
OFFSET(TYPE_CATCH_FRAME, CATCH_FRAME);
OFFSET(TYPE_RET_SMALL, RET_SMALL);
OFFSET(TYPE_ANN_FRAME, ANN_FRAME);
OFFSET(TYPE_RET_BCO, RET_BCO);
OFFSET(TYPE_RET_BIG, RET_BIG);
OFFSET(TYPE_RET_FUN, RET_FUN);
