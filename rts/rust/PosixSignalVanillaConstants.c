#include "rts/PosixSource.h"
#include "ClosureLayout.h"
#include "rts/RtsToHsIface.h"
#include <signal.h>

FIELD(IFACE_RUN_HANDLERS, HsIface, runHandlersPtr_closure, StgClosure *);
FIELD(FLAGS_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
OFFSET(SIGINFO_BYTES, sizeof(siginfo_t));
FIELD(SIGINFO_SIGNO, siginfo_t, si_signo, int);
