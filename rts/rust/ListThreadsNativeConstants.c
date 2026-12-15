#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "rts/RtsToHsIface.h"
#include "rts/storage/GC.h"

FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(GENERATION_BYTES, sizeof(generation));
FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(CAP_REG_CCCS, Capability, r.rCCCS, void *);
OFFSET(MUT_ARR_PAYLOAD, offsetof(StgMutArrPtrs, payload));
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
