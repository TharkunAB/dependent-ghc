#include "ClosureLayout.h"
#include "Capability.h"
#include "Sparks.h"
#include "rts/RtsToHsIface.h"

/* Measure spark fields for the selected RTS way. */
OFFSET(SPARK_NATIVE_PRESENT, 1);
#if defined(THREADED_RTS)
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(CAP_SPARK_CREATED, Capability, spark_stats.created, StgWord);
FIELD(CAP_SPARK_DUD, Capability, spark_stats.dud, StgWord);
FIELD(CAP_SPARK_OVERFLOWED, Capability, spark_stats.overflowed, StgWord);
FIELD(CAP_RUN_QUEUE_HD, Capability, run_queue_hd, StgTSO *);
FIELD(CAP_RUN_QUEUE_TL, Capability, run_queue_tl, StgTSO *);
FIELD(CAP_INBOX, Capability, inbox, Message *);
FIELD(CAP_SUSPENDED_CCALLS, Capability, suspended_ccalls, InCall *);
FIELD(INCALL_NEXT, InCall, next, InCall *);
FIELD(INCALL_SUSPENDED_TSO, InCall, suspended_tso, StgTSO *);
FIELD(SPARK_TOP, WSDeque, top, StgInt);
FIELD(SPARK_BOTTOM, WSDeque, bottom, StgInt);
FIELD(SPARK_MODULO, WSDeque, moduloSize, StgWord);
FIELD(SPARK_ELEMENTS, WSDeque, elements, void **);
FIELD(FLAGS_MAX_LOCAL_SPARKS, RTS_FLAGS, ParFlags.maxLocalSparks, uint32_t);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(IFACE_RUN_SPARKS, HsIface, runSparks_closure, StgClosure *);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(CLOSURE_TAG_MASK, TAG_MASK);
#endif
