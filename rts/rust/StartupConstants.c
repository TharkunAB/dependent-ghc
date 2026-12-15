#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/Block.h"

/* Note [Startup layout by RTS way]
 * ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
 * Hadrian compiles this probe with each RTS way's C headers and flags.
 * Rust uses these offsets to load and save STG thread state.
 * The probe object is not linked into the Rust RTS.
 */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(REG_L1, StgRegTable, rL1, StgWord64);
#if defined(PROFILING)
FIELD(REG_CCCS, StgRegTable, rCCCS, CostCentreStack *);
FIELD(TSO_CCCS, StgTSO, prof.cccs, CostCentreStack *);
#endif
FIELD(TSO_STACK, StgTSO, stackobj, StgStack *);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(TSO_TOTAL_STACK_WORDS, StgTSO, tot_stack_size, StgWord32);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_WORDS, StgStack, stack[0], StgWord);
FIELD(NURSERY_START, bdescr, start, StgPtr);
FIELD(NURSERY_FREE, bdescr, free, StgPtr);
FIELD(NURSERY_BLOCKS, bdescr, blocks, StgWord32);
FIELD(STOP_INFO, StgDeadThreadFrame, header.info, const StgInfoTable *);
FIELD(STOP_RESULT, StgDeadThreadFrame, result, StgClosure *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
#if defined(PROFILING)
FIELD(STOP_CCS, StgDeadThreadFrame, header.prof.ccs, CostCentreStack *);
FIELD(STOP_LDV, StgDeadThreadFrame, header.prof.hp.ldvw, StgWord);
OFFSET(STOP_BITMAP, (3 << BITMAP_BITS_SHIFT) | 2);
#else
OFFSET(STOP_BITMAP, 0);
#endif
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(STOP_TO_DEAD_BYTES, sizeof(StgDeadThreadFrame) - sizeof(StgStopFrame));
OFFSET(STACK_RESERVED_BYTES, RESERVED_STACK_WORDS * sizeof(StgWord));
OFFSET(BLOCK_SHIFT, BLOCK_SHIFT);
OFFSET(THREAD_FINISHED, ThreadFinished);
OFFSET(THREAD_COMPLETE, ThreadComplete);
OFFSET(STOP_FRAME_TYPE, STOP_FRAME);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
