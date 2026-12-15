#include "ClosureLayout.h"
#include "rts/RtsToHsIface.h"

/* Measure exception entry fields for the selected RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(IFACE_DIV_ZERO, HsIface, divZZeroException_closure, StgClosure *);
FIELD(IFACE_UNDERFLOW, HsIface, underflowException_closure, StgClosure *);
FIELD(IFACE_OVERFLOW, HsIface, overflowException_closure, StgClosure *);
OFFSET(TSO_BLOCKEX_BIT, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_BIT, TSO_INTERRUPTIBLE);
OFFSET(CATCH_FRAME_TYPE, CATCH_FRAME);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
