#include "ClosureLayout.h"
#include "Capability.h"
#include "Sparks.h"
#include "rts/RtsToHsIface.h"

/* Measure spark and capability fields for the selected RTS way. */
OFFSET(IFACE_FALSE, offsetof(HsIface, False_closure));
#if defined(THREADED_RTS)
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(CAP_NUMBER, Capability, no, uint32_t);
FIELD(CAP_RUN_QUEUE_COUNT, Capability, n_run_queue, uint32_t);
FIELD(CAP_RETURNING_TASK_COUNT, Capability, n_returning_tasks, uint32_t);
FIELD(CAP_SPARKS, Capability, sparks, SparkPool *);
FIELD(CAP_SPARK_CONVERTED, Capability, spark_stats.converted, StgWord);
FIELD(CAP_SPARK_FIZZLED, Capability, spark_stats.fizzled, StgWord);
OFFSET(CLOSURE_TAG_MASK, TAG_MASK);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(CLOSURE_TYPE_COUNT, N_CLOSURE_TYPES);
OFFSET(NON_SPARKABLE_FLAG, _NS);
#endif
