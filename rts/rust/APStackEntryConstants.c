#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/ClosureMacros.h"

/* Measure the AP_STACK entry fields for the selected RTS way. */
FIELD(AP_INFO, StgAP_STACK, header.info, const StgInfoTable *);
FIELD(AP_SIZE, StgAP_STACK, size, StgWord);
FIELD(AP_FUN, StgAP_STACK, fun, StgClosure *);
FIELD(IND_INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
OFFSET(AP_PAYLOAD, offsetof(StgAP_STACK, payload));
OFFSET(AP_STACK_TYPE, AP_STACK);
OFFSET(AP_STACK_SPLIM_WORDS, AP_STACK_SPLIM);
OFFSET(UPDATE_FRAME_WORDS, sizeofW(StgUpdateFrame));
#if defined(DEBUG)
OFFSET(THUNK_HEADER_WORDS, sizeofW(StgThunkHeader));
#endif
#if defined(TICKY_TICKY)
OFFSET(TICKY_ENABLED, 1);
#else
OFFSET(TICKY_ENABLED, 0);
#endif
