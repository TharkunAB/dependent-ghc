#include "rts/PosixSource.h"
#include "ClosureLayout.h"
#include "Capability.h"
#include "IOManagerInternals.h"
#include "Schedule.h"
#include <errno.h>
#include <poll.h>

#if defined(THREADED_RTS)
#error The native poll manager is for the vanilla RTS.
#endif

FIELD(IOMGR_INTERRUPT_FD_R, CapIOManager, interrupt_fd_r, int);
FIELD(IOMGR_INTERRUPT_FD_W, CapIOManager, interrupt_fd_w, int);
FIELD(IOMGR_CAP, CapIOManager, cap, Capability *);
FIELD(CAP_N_RUN_QUEUE, Capability, n_run_queue, uint32_t);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_BLOCK_FD, StgTSO, block_info.fd, HsInt);
FIELD(TSO_STACK, StgTSO, stackobj, StgStack *);
FIELD(STACK_SP, StgStack, sp, StgPtr);
OFFSET(IO_MANAGER_POLL_VALUE, IO_MANAGER_POLL);
OFFSET(IO_READ_VALUE, IORead);
OFFSET(IO_WRITE_VALUE, IOWrite);
OFFSET(IO_RESULT_ASYNC, IOSubmitResultAsyncContinue);
OFFSET(IO_RESULT_FAILED, IOOpOutcomeFailed);
OFFSET(IO_RESULT_CANCELLED, IOOpOutcomeCancelled);
OFFSET(BLOCKED_ON_READ_VALUE, BlockedOnRead);
OFFSET(BLOCKED_ON_WRITE_VALUE, BlockedOnWrite);
OFFSET(BLOCKED_ON_DELAY_VALUE, BlockedOnDelay);
OFFSET(BLOCK_INFO_NONCLOSURE, BlockInfoForceNonClosure);
OFFSET(NOT_BLOCKED_VALUE, NotBlocked);
OFFSET(SCHED_RUNNING_VALUE, SCHED_RUNNING);
OFFSET(POLLIN_VALUE, POLLIN);
OFFSET(POLLOUT_VALUE, POLLOUT);
OFFSET(POLLNVAL_VALUE, POLLNVAL);
OFFSET(EINTR_VALUE, EINTR);
OFFSET(EBADF_VALUE, EBADF);
