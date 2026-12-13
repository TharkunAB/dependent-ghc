#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS)
#error Native sequential collector requires the threaded RTS.
#endif

OFFSET(GC_CONFIG_SIZE, sizeof(struct GcConfig));
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(GEN_MARK, generation, mark, int);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(FLAGS_SIGNAL_HANDLERS, RTS_FLAGS, MiscFlags.install_signal_handlers, bool);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
OFFSET(STATIC_FLAG_A_VALUE, STATIC_FLAG_A);
OFFSET(STATIC_FLAG_B_VALUE, STATIC_FLAG_B);
