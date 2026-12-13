#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"
#include "rts/storage/InfoTables.h"
#include "rts/storage/ClosureMacros.h"
#include "Threads.h"

/* Measure retry stack fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(CATCH_RETRY_RUNNING, StgCatchRetryFrame, running_alt_code, StgWord);
FIELD(ATOM_CODE, StgAtomicallyFrame, code, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(RET_TYPE_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.type));
OFFSET(RET_LAYOUT_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.layout.bitmap));
OFFSET(RET_FUN_SIZE, offsetof(StgRetFun, size));
OFFSET(RET_FUN_HEADER_WORDS, sizeofW(StgRetFun));
OFFSET(BCO_BITMAP, offsetof(StgBCO, bitmap[0]));
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
OFFSET(CTOI_SPILL_WORD, CTOI_OLD_TUPLE_SPILL_WORDS_OFFSET);
OFFSET(ATOM_FRAME_TYPE, ATOMICALLY_FRAME);
OFFSET(CATCH_RETRY_FRAME_TYPE, CATCH_RETRY_FRAME);
OFFSET(CATCH_STM_FRAME_TYPE, CATCH_STM_FRAME);
OFFSET(UNDERFLOW_FRAME_TYPE, UNDERFLOW_FRAME);
OFFSET(RET_FUN_FRAME_TYPE, RET_FUN);
OFFSET(RET_BIG_FRAME_TYPE, RET_BIG);
OFFSET(RET_BCO_FRAME_TYPE, RET_BCO);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
