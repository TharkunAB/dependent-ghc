#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RtsFlags.h"
#include "rts/RtsToHsIface.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native weak finalizers require threaded tables-next-to-code RTS.
#endif

FIELD(FLAGS_INITIAL_STK_SIZE, RTS_FLAGS, GcFlags.initialStkSize, StgWord32);
FIELD(TASK_RUNNING_FINALIZERS, Task, running_finalizers, bool);
FIELD(WEAK_CFINALIZERS, StgWeak, cfinalizers, StgClosure *);
FIELD(WEAK_LINK, StgWeak, link, StgWeak *);
FIELD(CFINALIZER_PAYLOAD, StgCFinalizerList, link, StgClosure *);
OFFSET(MUT_ARRAY_PAYLOAD, offsetof(StgMutArrPtrs, payload));
FIELD(IFACE_RUN_FINALIZERS, HsIface, runFinalizzerBatch_closure, StgClosure *);
