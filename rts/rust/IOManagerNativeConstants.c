#include "ClosureLayout.h"
#include "IOManagerInternals.h"
#include <sys/eventfd.h>

/* Measure the I/O manager selected for each native RTS way. */
OFFSET(IOMGR_BYTES, sizeof(CapIOManager));
FIELD(IOMGR_CAP, CapIOManager, cap, Capability *);
#if defined(IOMGR_ENABLED_MIO_POSIX)
OFFSET(IO_MANAGER_DEFAULT_VALUE, IO_MANAGER_MIO_POSIX);
FIELD(IOMGR_CONTROL_FD, CapIOManager, control_fd, int);
#endif
#if defined(IOMGR_ENABLED_POLL)
OFFSET(IO_MANAGER_DEFAULT_VALUE, IO_MANAGER_POLL);
#if !defined(HAVE_PREEMPTION) || !defined(HAVE_EVENTFD)
#error The native poll manager needs preemption and eventfd on this host.
#endif
FIELD(IOMGR_AIOP_TABLE, CapIOManager, aiop_table, ClosureTable);
OFFSET(CLOSURE_TABLE_COMPACT_VALUE, ClosureTableCompact);
FIELD(IOMGR_TIMEOUT_QUEUE, CapIOManager, timeout_queue, StgTimeoutQueue *);
FIELD(IOMGR_INTERRUPT_FD_R, CapIOManager, interrupt_fd_r, int);
FIELD(IOMGR_INTERRUPT_FD_W, CapIOManager, interrupt_fd_w, int);
FIELD(IOMGR_FULL_POLL_TABLE, CapIOManager, full_poll_table, struct pollfd *);
FIELD(IOMGR_AIOP_POLL_TABLE, CapIOManager, aiop_poll_table, struct pollfd *);
OFFSET(POLL_FD_BYTES, sizeof(struct pollfd));
OFFSET(POLLIN_VALUE, POLLIN);
OFFSET(EVENTFD_FLAGS, EFD_CLOEXEC | EFD_NONBLOCK);
#endif
