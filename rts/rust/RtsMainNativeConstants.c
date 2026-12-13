#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "RtsAPI.h"

/* Measure the scheduler result path for each native RTS way. */
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(TASK_INCALL, Task, incall, InCall *);
FIELD(INCALL_STATUS, InCall, rstat, SchedulerStatus);
GHC_STATIC_ASSERT(NoStatus == 0 && Success == 1 && Killed == 2
                  && Interrupted == 3 && HeapExhausted == 4,
                  "Rust main decodes the native scheduler status values");
