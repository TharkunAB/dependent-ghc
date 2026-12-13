#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/RtsToHsIface.h"

/* Measure synchronous exception and scheduler fields for this RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(ATOM_CODE, StgAtomicallyFrame, code, StgClosure *);
FIELD(CATCH_HANDLER, StgCatchFrame, handler, StgClosure *);
FIELD(CATCH_STM_HANDLER, StgCatchSTMFrame, handler, StgClosure *);
FIELD(IFACE_TRUE, HsIface, True_closure, StgClosure *);
FIELD(THUNK_EXCEPTION, StgThunk, payload[0], StgClosure *);
OFFSET(STACK_WORDS, offsetof(StgStack, stack));
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(ATOM_FRAME_BYTES, sizeof(StgAtomicallyFrame));
OFFSET(CATCH_FRAME_BYTES, sizeof(StgCatchFrame));
OFFSET(CATCH_STM_FRAME_BYTES, sizeof(StgCatchSTMFrame));
OFFSET(ATOM_FRAME_TYPE, ATOMICALLY_FRAME);
OFFSET(CATCH_FRAME_TYPE, CATCH_FRAME);
OFFSET(STOP_FRAME_TYPE, STOP_FRAME);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(THUNK_1_0_TYPE, THUNK_1_0);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(TSO_BLOCKEX_VALUE, TSO_BLOCKEX);
OFFSET(TSO_INTERRUPTIBLE_VALUE, TSO_INTERRUPTIBLE);
OFFSET(TSO_STOP_ON_EXCEPTION_VALUE, TSO_STOP_ON_EXCEPTION);
#if defined(TICKY_TICKY)
OFFSET(TICKY_ENABLED, 1);
#else
OFFSET(TICKY_ENABLED, 0);
#endif
