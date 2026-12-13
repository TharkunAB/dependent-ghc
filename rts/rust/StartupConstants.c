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
#if defined(PROFILING)
FIELD(REG_CCCS, StgRegTable, rCCCS, CostCentreStack *);
FIELD(TSO_CCCS, StgTSO, prof.cccs, CostCentreStack *);
#endif
FIELD(TSO_STACK, StgTSO, stackobj, StgStack *);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_WORDS, StgStack, stack[0], StgWord);
FIELD(NURSERY_START, bdescr, start, StgPtr);
FIELD(NURSERY_FREE, bdescr, free, StgPtr);
FIELD(NURSERY_BLOCKS, bdescr, blocks, StgWord32);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(STACK_RESERVED_BYTES, RESERVED_STACK_WORDS * sizeof(StgWord));
OFFSET(BLOCK_SHIFT, BLOCK_SHIFT);
OFFSET(THREAD_FINISHED, ThreadFinished);
