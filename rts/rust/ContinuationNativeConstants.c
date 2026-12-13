#include "ClosureLayout.h"
#include "Capability.h"
#include "Threads.h"
#include "rts/RtsToHsIface.h"
#include "rts/storage/ClosureMacros.h"
#include "rts/storage/InfoTables.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(x86_64_HOST_ARCH)
#error Native continuation entries require x86-64 tables-next-to-code.
#endif

/* Measure continuation and stack fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(PROMPT_FRAME_TAG, StgPromptFrame, tag, StgPromptTag);
FIELD(UNDERFLOW_NEXT, StgUnderflowFrame, next_chunk, StgStack *);
FIELD(CONT_APPLY_MASK, StgContinuation, apply_mask_frame, const StgInfoTable *);
FIELD(CONT_MASK_OFFSET, StgContinuation, mask_frame_offset, StgWord);
FIELD(CONT_STACK_SIZE, StgContinuation, stack_size, StgWord);
FIELD(IFACE_NO_MATCH, HsIface, noMatchingContinuationPrompt_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(STACK_WORDS, offsetof(StgStack, stack));
OFFSET(UNDERFLOW_WORDS, sizeofW(StgUnderflowFrame));
OFFSET(CONT_STACK, offsetof(StgContinuation, stack));
OFFSET(CONT_HEADER_WORDS, sizeofW(StgContinuation));
OFFSET(RET_TYPE_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.type));
OFFSET(RET_LAYOUT_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.layout.bitmap));
OFFSET(RET_FUN_SIZE, offsetof(StgRetFun, size));
OFFSET(RET_FUN_HEADER_WORDS, sizeofW(StgRetFun));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap[0]));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(CTOI_SPILL_WORD, CTOI_OLD_TUPLE_SPILL_WORDS_OFFSET);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(PRIM_TYPE, PRIM);
OFFSET(CONTINUATION_TYPE, CONTINUATION);
OFFSET(UNDERFLOW_FRAME_TYPE, UNDERFLOW_FRAME);
OFFSET(STOP_FRAME_TYPE, STOP_FRAME);
OFFSET(UPDATE_FRAME_TYPE, UPDATE_FRAME);
OFFSET(ATOM_FRAME_TYPE, ATOMICALLY_FRAME);
OFFSET(CATCH_RETRY_FRAME_TYPE, CATCH_RETRY_FRAME);
OFFSET(CATCH_STM_FRAME_TYPE, CATCH_STM_FRAME);
OFFSET(RET_FUN_FRAME_TYPE, RET_FUN);
OFFSET(RET_BIG_FRAME_TYPE, RET_BIG);
OFFSET(RET_BCO_FRAME_TYPE, RET_BCO);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
