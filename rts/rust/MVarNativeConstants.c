#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/TSO.h"

/* Measure MVar and STG fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(MVAR_INFO, StgMVar, header.info, const StgInfoTable *);
FIELD(MVAR_HEAD, StgMVar, head, StgMVarTSOQueue *);
FIELD(MVAR_TAIL, StgMVar, tail, StgMVarTSOQueue *);
FIELD(MVAR_VALUE, StgMVar, value, StgClosure *);
FIELD(QUEUE_INFO, StgMVarTSOQueue, header.info, const StgInfoTable *);
FIELD(QUEUE_LINK, StgMVarTSOQueue, link, StgMVarTSOQueue *);
FIELD(QUEUE_TSO, StgMVarTSOQueue, tso, StgTSO *);
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_BLOCK_MVAR, StgTSO, block_info.mvar, StgMVar *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_DIRTY, StgStack, dirty, StgWord8);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(QUEUE_BYTES, sizeof(StgMVarTSOQueue));
OFFSET(BLOCKED_ON_MVAR_VALUE, BlockedOnMVar);
OFFSET(BLOCKED_ON_MVAR_READ_VALUE, BlockedOnMVarRead);
OFFSET(SPIN_COUNT_VALUE, SPIN_COUNT);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
