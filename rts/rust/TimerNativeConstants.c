#include "ClosureLayout.h"
#include "Capability.h"
#include "IdleGC.h"
#include "rts/EventLogWriter.h"
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <sys/eventfd.h>
#include <time.h>

/* Measure the Linux timer ABI for the selected RTS way. */
FIELD(FLAGS_TICK_INTERVAL, RTS_FLAGS, MiscFlags.tickInterval, Time);
FIELD(FLAGS_CONTEXT_TICKS, RTS_FLAGS, ConcFlags.ctxtSwitchTicks, int);
#if defined(THREADED_RTS)
FIELD(FLAGS_EVENTLOG_FLUSH_TICKS, RTS_FLAGS, TraceFlags.eventlogFlushTicks, int);
#endif
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
OFFSET(EVENTLOG_RUNNING_VALUE, EVENTLOG_RUNNING);
OFFSET(EVENTFD_FLAGS, EFD_CLOEXEC | EFD_NONBLOCK);
OFFSET(POLLIN_VALUE, POLLIN);
OFFSET(EINTR_VALUE, EINTR);
OFFSET(EAGAIN_VALUE, EAGAIN);
OFFSET(SIG_SETMASK_VALUE, SIG_SETMASK);
OFFSET(SIGSET_BYTES, sizeof(sigset_t));
OFFSET(SIGSET_ALIGNMENT, _Alignof(sigset_t));
OFFSET(PTHREAD_T_BYTES, sizeof(pthread_t));
OFFSET(TIMESPEC_BYTES, sizeof(struct timespec));
FIELD(TIMESPEC_NANOSECONDS, struct timespec, tv_nsec, long);
OFFSET(POLLFD_BYTES, sizeof(struct pollfd));
FIELD(POLLFD_EVENTS, struct pollfd, events, short);
#if defined(HAVE_PREEMPTION)
OFFSET(PREEMPTION_ENABLED, 1);
#else
OFFSET(PREEMPTION_ENABLED, 0);
#endif
#if defined(THREADED_IDLEGC)
OFFSET(THREADED_IDLEGC_ENABLED, 1);
#else
OFFSET(THREADED_IDLEGC_ENABLED, 0);
#endif
