#include "ClosureLayout.h"
#include "Capability.h"
#include "IOManagerInternals.h"
#include "rts/RtsToHsIface.h"

#if !defined(THREADED_RTS)
#error Native MIO lifecycle requires the threaded RTS.
#endif

FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(IOMGR_CONTROL_FD, CapIOManager, control_fd, int);
FIELD(IFACE_ENSURE_IOMGR, HsIface, ensureIOManagerIsRunning_closure, StgClosure *);
FIELD(IFACE_CAP_CHANGED, HsIface, ioManagerCapabilitiesChanged_closure, StgClosure *);
OFFSET(IO_MANAGER_MIO_POSIX_VALUE, IO_MANAGER_MIO_POSIX);
