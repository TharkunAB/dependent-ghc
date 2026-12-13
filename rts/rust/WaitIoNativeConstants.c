#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/RtsToHsIface.h"

FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(IFACE_RAISE_PRIM_IO, HsIface, raisePrimIOException_info, StgClosure *);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(THREAD_BLOCKED_VALUE, ThreadBlocked);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(IO_FRAME_BITMAP, MK_SMALL_BITMAP(2, 3));
