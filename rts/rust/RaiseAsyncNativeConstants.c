#include "ClosureLayout.h"
#include "Capability.h"
#include "Threads.h"
#include "rts/storage/ClosureMacros.h"
#include "rts/storage/InfoTables.h"

/* Measure stack and frame fields for the selected RTS way. */
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(UPDATEE, StgUpdateFrame, updatee, StgClosure *);
FIELD(CATCH_HANDLER, StgCatchFrame, handler, StgClosure *);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(ATOM_CODE, StgAtomicallyFrame, code, StgClosure *);
FIELD(AP_STACK_INFO, StgAP_STACK, header.info, const StgInfoTable *);
FIELD(AP_STACK_SIZE, StgAP_STACK, size, StgWord);
FIELD(AP_STACK_FUN, StgAP_STACK, fun, StgClosure *);
FIELD(THUNK_INFO, StgThunk, header.info, const StgInfoTable *);
#if defined(DEBUG)
FIELD(FLAGS_SANITY, RTS_FLAGS, DebugFlags.sanity, bool);
#endif
OFFSET(AP_STACK_PAYLOAD, offsetof(StgAP_STACK, payload));
OFFSET(THUNK_PAYLOAD, offsetof(StgThunk, payload));
OFFSET(AP_STACK_HEADER_WORDS, sizeofW(StgAP_STACK));
OFFSET(THUNK_HEADER_WORDS, sizeofW(StgThunk));
OFFSET(UPDATE_FRAME_WORDS, sizeofW(StgUpdateFrame));
OFFSET(STOP_FRAME_WORDS, sizeofW(StgStopFrame));
OFFSET(ATOM_FRAME_WORDS, sizeofW(StgAtomicallyFrame));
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
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
#if defined(TICKY_TICKY)
OFFSET(TICKY_ENABLED, 1);
#else
OFFSET(TICKY_ENABLED, 0);
#endif
