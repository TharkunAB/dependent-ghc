#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/GCThread.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving root marking requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_CAP, gc_thread, cap, Capability *);
FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
