#include "ClosureLayout.h"
#include "Capability.h"
#include "RaiseAsync.h"

/* Measure debugger flag and update-message fields. */
OFFSET(UPD_MESSAGE_WORDS, sizeofW(MessageUpdTSOFlag));
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(MSG_INFO, MessageUpdTSOFlag, header.info, const StgInfoTable *);
FIELD(MSG_TSO, MessageUpdTSOFlag, tso, StgTSO *);
FIELD(MSG_FLAG, MessageUpdTSOFlag, flag, StgWord);
FIELD(MSG_SET, MessageUpdTSOFlag, set, StgWord);
OFFSET(STOP_NEXT_BREAKPOINT_FLAG, TSO_STOP_NEXT_BREAKPOINT);
OFFSET(STOP_AFTER_RETURN_FLAG, TSO_STOP_AFTER_RETURN);
OFFSET(STOP_ON_EXCEPTION_FLAG, TSO_STOP_ON_EXCEPTION);
