#include "ClosureLayout.h"
#include "Capability.h"

/* Measure the native write-barrier fields for each RTS way. */
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(TSO_DIRTY, StgTSO, dirty, StgWord32);
FIELD(TSO_LINK, StgTSO, _link, StgTSO *);
FIELD(TSO_PREV, StgTSO, block_info.prev, StgTSO *);
FIELD(STACK_DIRTY, StgStack, dirty, StgWord8);
FIELD(MVAR_HEAD, StgMVar, head, StgMVarTSOQueue *);
FIELD(MVAR_TAIL, StgMVar, tail, StgMVarTSOQueue *);
