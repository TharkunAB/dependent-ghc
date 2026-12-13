#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native complex scanner requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
OFFSET(INFO_PTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.ptrs));
OFFSET(INFO_NPTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.nptrs));
OFFSET(HEADER_WORDS, sizeofW(StgClosure));
OFFSET(BCO_WORDS, sizeofW(StgBCO));
OFFSET(BCO_SIZE, offsetof(StgBCO, size));
OFFSET(HALFWORD_BYTES, sizeof(StgHalfWord));
OFFSET(BCO_INSTRS, offsetof(StgBCO, instrs));
OFFSET(BCO_LITERALS, offsetof(StgBCO, literals));
OFFSET(BCO_PTRS, offsetof(StgBCO, ptrs));
OFFSET(MUT_VAR_WORDS, sizeofW(StgMutVar));
OFFSET(MUT_VAR_VAR, offsetof(StgMutVar, var));
OFFSET(MVAR_WORDS, sizeofW(StgMVar));
OFFSET(MVAR_HEAD, offsetof(StgMVar, head));
OFFSET(MVAR_TAIL, offsetof(StgMVar, tail));
OFFSET(MVAR_VALUE, offsetof(StgMVar, value));
OFFSET(TVAR_WORDS, sizeofW(StgTVar));
OFFSET(TVAR_VALUE, offsetof(StgTVar, current_value));
OFFSET(TVAR_QUEUE, offsetof(StgTVar, first_watch_queue_entry));
OFFSET(BLOCKING_QUEUE_WORDS, sizeofW(StgBlockingQueue));
OFFSET(BLOCKING_QUEUE_LINK, offsetof(StgBlockingQueue, link));
OFFSET(BLOCKING_QUEUE_BH, offsetof(StgBlockingQueue, bh));
OFFSET(BLOCKING_QUEUE_OWNER, offsetof(StgBlockingQueue, owner));
OFFSET(BLOCKING_QUEUE_QUEUE, offsetof(StgBlockingQueue, queue));
OFFSET(SELECTOR_WORDS, sizeofW(StgSelector));
OFFSET(SELECTOR_SELECTEE, offsetof(StgSelector, selectee));
OFFSET(AP_STACK_WORDS, sizeofW(StgAP_STACK));
OFFSET(AP_STACK_SIZE, offsetof(StgAP_STACK, size));
OFFSET(AP_STACK_FUN, offsetof(StgAP_STACK, fun));
OFFSET(AP_STACK_PAYLOAD, offsetof(StgAP_STACK, payload));
OFFSET(STACK_WORDS, sizeofW(StgStack));
OFFSET(STACK_SIZE, offsetof(StgStack, stack_size));
OFFSET(STACK_SP, offsetof(StgStack, sp));
OFFSET(STACK_DIRTY, offsetof(StgStack, dirty));
OFFSET(STACK_PAYLOAD, offsetof(StgStack, stack));
OFFSET(TSO_WORDS, sizeofW(StgTSO));
OFFSET(CONTINUATION_WORDS, sizeofW(StgContinuation));
OFFSET(CONTINUATION_SIZE, offsetof(StgContinuation, stack_size));
OFFSET(CONTINUATION_PAYLOAD, offsetof(StgContinuation, stack));
OFFSET(ARR_WORDS, sizeofW(StgArrBytes));
OFFSET(ARR_BYTES, offsetof(StgArrBytes, bytes));
OFFSET(MUT_ARR_WORDS, sizeofW(StgMutArrPtrs));
OFFSET(MUT_ARR_PTRS, offsetof(StgMutArrPtrs, ptrs));
OFFSET(MUT_ARR_SIZE, offsetof(StgMutArrPtrs, size));
OFFSET(MUT_ARR_PAYLOAD, offsetof(StgMutArrPtrs, payload));
OFFSET(MUT_ARR_CARD_BITS, MUT_ARR_PTRS_CARD_BITS);
OFFSET(SMALL_MUT_ARR_WORDS, sizeofW(StgSmallMutArrPtrs));
OFFSET(SMALL_MUT_ARR_PTRS, offsetof(StgSmallMutArrPtrs, ptrs));
OFFSET(SMALL_MUT_ARR_PAYLOAD, offsetof(StgSmallMutArrPtrs, payload));
OFFSET(TREC_WORDS, sizeofW(StgTRecChunk));
OFFSET(TREC_PREV, offsetof(StgTRecChunk, prev_chunk));
OFFSET(TREC_NEXT_IDX, offsetof(StgTRecChunk, next_entry_idx));
OFFSET(TREC_ENTRIES, offsetof(StgTRecChunk, entries));
OFFSET(TREC_ENTRY_BYTES, sizeof(TRecEntry));
OFFSET(TREC_TVAR, offsetof(TRecEntry, tvar));
OFFSET(TREC_EXPECTED, offsetof(TRecEntry, expected_value));
OFFSET(TREC_NEW, offsetof(TRecEntry, new_value));
OFFSET(TREC_MAX, TREC_CHUNK_NUM_ENTRIES);
OFFSET(TYPE_MVAR_CLEAN, MVAR_CLEAN);
OFFSET(TYPE_MVAR_DIRTY, MVAR_DIRTY);
OFFSET(TYPE_TVAR, TVAR);
OFFSET(TYPE_BCO, BCO);
OFFSET(TYPE_MUT_VAR_CLEAN, MUT_VAR_CLEAN);
OFFSET(TYPE_MUT_VAR_DIRTY, MUT_VAR_DIRTY);
OFFSET(TYPE_BLOCKING_QUEUE, BLOCKING_QUEUE);
OFFSET(TYPE_THUNK_SELECTOR, THUNK_SELECTOR);
OFFSET(TYPE_AP_STACK, AP_STACK);
OFFSET(TYPE_PAP, PAP);
OFFSET(TYPE_AP, AP);
OFFSET(TYPE_ARR_WORDS, ARR_WORDS);
OFFSET(TYPE_MUT_ARR_PTRS_CLEAN, MUT_ARR_PTRS_CLEAN);
OFFSET(TYPE_MUT_ARR_PTRS_DIRTY, MUT_ARR_PTRS_DIRTY);
OFFSET(TYPE_MUT_ARR_PTRS_FROZEN_CLEAN, MUT_ARR_PTRS_FROZEN_CLEAN);
OFFSET(TYPE_MUT_ARR_PTRS_FROZEN_DIRTY, MUT_ARR_PTRS_FROZEN_DIRTY);
OFFSET(TYPE_SMALL_MUT_ARR_PTRS_CLEAN, SMALL_MUT_ARR_PTRS_CLEAN);
OFFSET(TYPE_SMALL_MUT_ARR_PTRS_DIRTY, SMALL_MUT_ARR_PTRS_DIRTY);
OFFSET(TYPE_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN, SMALL_MUT_ARR_PTRS_FROZEN_CLEAN);
OFFSET(TYPE_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY, SMALL_MUT_ARR_PTRS_FROZEN_DIRTY);
OFFSET(TYPE_TSO, TSO);
OFFSET(TYPE_STACK, STACK);
OFFSET(TYPE_MUT_PRIM, MUT_PRIM);
OFFSET(TYPE_TREC_CHUNK, TREC_CHUNK);
OFFSET(TYPE_CONTINUATION, CONTINUATION);
