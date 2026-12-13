#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"
#include "rts/RtsToHsIface.h"

/* Measure STM primop fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(TVAR_CURRENT, StgTVar, current_value, StgClosure *);
FIELD(ATOM_CODE, StgAtomicallyFrame, code, StgClosure *);
FIELD(ATOM_RESULT, StgAtomicallyFrame, result, StgClosure *);
FIELD(CATCH_STM_CODE, StgCatchSTMFrame, code, StgClosure *);
FIELD(CATCH_RETRY_ALT, StgCatchRetryFrame, alt_code, StgClosure *);
FIELD(CATCH_RETRY_RUNNING_ALT, StgCatchRetryFrame, running_alt_code, StgWord);
FIELD(IFACE_NESTED_ATOMICALLY, HsIface, nestedAtomically_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(ATOM_FRAME_SIZE, sizeof(StgAtomicallyFrame));
OFFSET(CATCH_STM_FRAME_SIZE, sizeof(StgCatchSTMFrame));
OFFSET(CATCH_RETRY_FRAME_SIZE, sizeof(StgCatchRetryFrame));
OFFSET(ATOM_FRAME_TYPE, ATOMICALLY_FRAME);
OFFSET(CATCH_STM_FRAME_TYPE, CATCH_STM_FRAME);
OFFSET(CATCH_RETRY_FRAME_TYPE, CATCH_RETRY_FRAME);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
