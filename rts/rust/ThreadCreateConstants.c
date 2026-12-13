#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "Schedule.h"
#include "Task.h"
#include "rts/storage/Block.h"

/* Measure thread and stack fields for the selected native RTS way. */
OFFSET(TSO_WORDS, sizeofW(StgTSO));
OFFSET(TSO_BYTES, sizeof(StgTSO));
OFFSET(STACK_WORDS, sizeofW(StgStack));
OFFSET(STOP_WORDS, sizeofW(StgStopFrame));
OFFSET(MIN_THREAD_WORDS,
       RESERVED_STACK_WORDS + sizeofW(StgStopFrame) + 3
       + sizeofW(StgStack) + sizeofW(StgTSO));
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(MBLOCK_WORDS, MBLOCK_SIZE_W);
OFFSET(FIRST_BLOCK_WORDS, FIRST_BLOCK_OFF / sizeof(W_));
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(STACK_DIRTY_VALUE, STACK_DIRTY);
OFFSET(TSO_LOCKED_VALUE, TSO_LOCKED);
FIELD(STACK_INFO, StgStack, header.info, const StgInfoTable *);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(STACK_DIRTY, StgStack, dirty, StgWord8);
FIELD(STACK_MARKING, StgStack, marking, StgWord8);
FIELD(STACK_SP, StgStack, sp, StgPtr);
OFFSET(STACK_DATA, offsetof(StgStack, stack));
FIELD(TSO_INFO, StgTSO, header.info, const StgInfoTable *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(TSO_STACK, StgTSO, stackobj, StgStack *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_BLOCK_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(TSO_ID, StgTSO, id, StgThreadID);
FIELD(TSO_SAVED_ERRNO, StgTSO, saved_errno, StgWord32);
FIELD(TSO_DIRTY, StgTSO, dirty, StgWord32);
FIELD(TSO_BOUND, StgTSO, bound, InCall *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_LABEL, StgTSO, label, StgArrBytes *);
FIELD(TSO_BLOCKED_EXCEPTIONS, StgTSO, blocked_exceptions, void *);
FIELD(TSO_BQ, StgTSO, bq, StgBlockingQueue *);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(TSO_TOTAL_STACK, StgTSO, tot_stack_size, StgWord32);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(TASK_PREFERRED, Task, preferred_capability, int);
