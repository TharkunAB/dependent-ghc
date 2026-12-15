#include "ClosureLayout.h"
#include "Capability.h"
#include "RaiseAsync.h"

FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_INBOX, Capability, inbox, Message *);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_HP_LIM, Capability, r.rHpLim, StgPtr);
FIELD(CAP_INTERRUPT, Capability, interrupt, int);
FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(MSG_LINK, Message, link, Message *);
FIELD(MSG_WAKEUP_TSO, MessageWakeup, tso, StgTSO *);
FIELD(MSG_BLACKHOLE_TSO, MessageBlackHole, tso, StgTSO *);
FIELD(MSG_THROWTO_SOURCE, MessageThrowTo, source, StgTSO *);
FIELD(MSG_UPD_TSO, MessageUpdTSOFlag, tso, StgTSO *);
FIELD(MSG_UPD_FLAG, MessageUpdTSOFlag, flag, StgWord);
FIELD(MSG_UPD_SET, MessageUpdTSOFlag, set, StgWord);
OFFSET(THROWTO_SUCCESS_RTS, THROWTO_SUCCESS);
OFFSET(THROWTO_BLOCKED_RTS, THROWTO_BLOCKED);
OFFSET(SPIN_COUNT_RTS, SPIN_COUNT);
