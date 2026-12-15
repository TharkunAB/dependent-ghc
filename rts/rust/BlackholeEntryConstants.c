#include "ClosureLayout.h"
#include "Capability.h"

FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(TSO_BLOCK_INFO_BH, StgTSO, block_info.bh, MessageBlackHole *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(MSG_INFO, MessageBlackHole, header.info, const StgInfoTable *);
FIELD(MSG_LINK, MessageBlackHole, link, MessageBlackHole *);
FIELD(MSG_TSO, MessageBlackHole, tso, StgTSO *);
FIELD(MSG_BH, MessageBlackHole, bh, StgClosure *);
OFFSET(MSG_WORDS, sizeofW(MessageBlackHole));
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(THREAD_RUN_GHC, ThreadRunGHC);
OFFSET(THREAD_BLOCKED, ThreadBlocked);
OFFSET(BLOCKED_ON_BLACKHOLE, BlockedOnBlackHole);
OFFSET(SPIN_COUNT_RTS, SPIN_COUNT);
