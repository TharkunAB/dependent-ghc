#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "Threads.h"
#include "Updates.h"
#include "rts/RtsToHsIface.h"
#include "sm/Storage.h"

#if !defined(TABLES_NEXT_TO_CODE) || !defined(USE_INLINE_SRT_FIELD)
#error Native thread pause requires inline-SRT tables next to code.
#endif

/* Measure pause, update, and stack growth fields for this RTS way. */
FIELD(CAP_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_TOTAL_STACK, StgTSO, tot_stack_size, StgWord32);
FIELD(STACK_INFO, StgStack, header.info, const StgInfoTable *);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(STACK_DIRTY, StgStack, dirty, StgWord8);
FIELD(STACK_MARKING, StgStack, marking, StgWord8);
FIELD(STACK_SP, StgStack, sp, StgPtr);
OFFSET(STACK_DATA, offsetof(StgStack, stack));
OFFSET(STACK_WORDS, sizeofW(StgStack));
FIELD(UPDATE_UPDATEE, StgUpdateFrame, updatee, StgClosure *);
OFFSET(UPDATE_WORDS, sizeofW(StgUpdateFrame));
FIELD(UNDERFLOW_INFO, StgUnderflowFrame, info, const StgInfoTable *);
FIELD(UNDERFLOW_NEXT, StgUnderflowFrame, next_chunk, StgStack *);
OFFSET(UNDERFLOW_WORDS, sizeofW(StgUnderflowFrame));
FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(BQ_OWNER, StgBlockingQueue, owner, StgTSO *);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(RET_TYPE_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.type));
OFFSET(RET_LAYOUT_BACK, sizeof(StgRetInfoTable) - offsetof(StgRetInfoTable, i.layout.bitmap));
OFFSET(RET_FUN_WORDS, sizeofW(StgRetFun));
FIELD(RET_FUN_SIZE, StgRetFun, size, StgWord);
FIELD(BCO_BITMAP, StgBCO, bitmap[0], StgWord);
OFFSET(BITMAP_SIZE_MASK_VALUE, BITMAP_SIZE_MASK);
FIELD(FLAGS_SQUEEZE, RTS_FLAGS, GcFlags.squeezeUpdFrames, bool);
FIELD(FLAGS_MAX_STACK, RTS_FLAGS, GcFlags.maxStkSize, uint32_t);
FIELD(FLAGS_CHUNK_SIZE, RTS_FLAGS, GcFlags.stkChunkSize, uint32_t);
FIELD(FLAGS_CHUNK_BUFFER, RTS_FLAGS, GcFlags.stkChunkBufferSize, uint32_t);
FIELD(IFACE_STACK_OVERFLOW, HsIface, stackOverflow_closure, StgClosure *);
OFFSET(TSO_SQUEEZED_VALUE, TSO_SQUEEZED);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(TYPE_UPDATE, UPDATE_FRAME);
OFFSET(TYPE_UNDERFLOW, UNDERFLOW_FRAME);
OFFSET(TYPE_STOP, STOP_FRAME);
OFFSET(TYPE_RET_FUN, RET_FUN);
OFFSET(TYPE_RET_BIG, RET_BIG);
OFFSET(TYPE_RET_BCO, RET_BCO);
OFFSET(TYPE_IND, IND);
OFFSET(TYPE_IND_STATIC, IND_STATIC);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
