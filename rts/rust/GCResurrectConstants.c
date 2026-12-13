#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/RtsToHsIface.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native thread resurrection requires threaded tables-next-to-code RTS.
#endif

FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgThreadWhyBlocked);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(IFACE_BLOCKED_MVAR, HsIface, blockedIndefinitelyOnMVar_closure, StgClosure *);
FIELD(IFACE_BLOCKED_STM, HsIface, blockedIndefinitelyOnSTM_closure, StgClosure *);
FIELD(IFACE_NON_TERMINATION, HsIface, nonTermination_closure, StgClosure *);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(WHY_MASK_VALUE, UntagWhyBlocked(-1));
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(BLOCKED_ON_MVAR_VALUE, BlockedOnMVar);
OFFSET(BLOCKED_ON_MVAR_READ_VALUE, BlockedOnMVarRead);
OFFSET(BLOCKED_ON_BLACKHOLE_VALUE, BlockedOnBlackHole);
OFFSET(BLOCKED_ON_STM_VALUE, BlockedOnSTM);
OFFSET(BLOCKED_ON_MSG_THROWTO_VALUE, BlockedOnMsgThrowTo);
