#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving object scavenging requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_CAP, gc_thread, cap, Capability *);
FIELD(GCT_EAGER, gc_thread, eager_promotion, bool);
FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
FIELD(GEN_NO, generation, no, uint32_t);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(WEAK_KEY, offsetof(StgWeak, key));
OFFSET(MVAR_HEAD, offsetof(StgMVar, head));
OFFSET(MVAR_TAIL, offsetof(StgMVar, tail));
OFFSET(MVAR_VALUE, offsetof(StgMVar, value));
OFFSET(TVAR_VALUE, offsetof(StgTVar, current_value));
OFFSET(TVAR_QUEUE, offsetof(StgTVar, first_watch_queue_entry));
OFFSET(MUT_VAR_VALUE, offsetof(StgMutVar, var));
OFFSET(TYPE_WEAK, WEAK);
OFFSET(TYPE_MVAR_CLEAN, MVAR_CLEAN);
OFFSET(TYPE_MVAR_DIRTY, MVAR_DIRTY);
OFFSET(TYPE_TVAR, TVAR);
OFFSET(TYPE_MUT_VAR_CLEAN, MUT_VAR_CLEAN);
OFFSET(TYPE_MUT_VAR_DIRTY, MUT_VAR_DIRTY);
