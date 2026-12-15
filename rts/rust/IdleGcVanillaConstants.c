#include "ClosureLayout.h"
#include "IdleGC.h"

#if defined(THREADED_RTS) || !defined(THREADED_IDLEGC)
#error The native vanilla idle GC requires preemption.
#endif

FIELD(FLAGS_IDLE_DELAY, RTS_FLAGS, GcFlags.idleGCDelayTime, Time);
FIELD(FLAGS_INTER_IDLE_WAIT, RTS_FLAGS, GcFlags.interIdleGCWait, Time);
FIELD(FLAGS_DO_IDLE_GC, RTS_FLAGS, GcFlags.doIdleGC, bool);
FIELD(FLAGS_TICK_INTERVAL, RTS_FLAGS, MiscFlags.tickInterval, Time);
