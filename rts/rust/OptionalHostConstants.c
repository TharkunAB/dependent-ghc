#include "ClosureLayout.h"
#include "Rts.h"
#include "RtsFlags.h"

#if USE_LIBDW
#error The native Rust RTS requires a build without libdw.
#endif

OFFSET(OPTIONAL_HOST_CONFIGURED, 1);
FIELD(FLAGS_DO_HEAP_PROF, RTS_FLAGS, ProfFlags.doHeapProfile, uint32_t);
FIELD(FLAGS_TRACE_TICKY, RTS_FLAGS, TraceFlags.ticky, bool);
