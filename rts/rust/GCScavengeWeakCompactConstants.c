#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native weak and compact scanning requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(WEAK_VALUE, StgWeak, value, StgClosure *);
FIELD(WEAK_KEY, StgWeak, key, StgClosure *);
FIELD(WEAK_FINALIZER, StgWeak, finalizer, StgClosure *);
FIELD(WEAK_CFINALIZERS, StgWeak, cfinalizers, StgClosure *);
FIELD(COMPACT_HASH, StgCompactNFData, hash, struct hashtable *);
