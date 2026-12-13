#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native compact-or-sweep dispatch requires threaded tables-next-to-code RTS.
#endif

FIELD(GEN_COMPACT, generation, compact, int);
FIELD(GCT_SCAVENGED_STATIC, gc_thread, scavenged_static_objects, StgClosure *);
