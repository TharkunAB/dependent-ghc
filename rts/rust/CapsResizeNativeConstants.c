#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"
#include "Schedule.h"

/* Measure the capability resize ABI for the selected RTS way. */
OFFSET(_CAPS_RESIZE_LAYOUT_VALUE, 1);
#if defined(THREADED_RTS)
FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(CAP_DISABLED, Capability, disabled, bool);
FIELD(CAP_IOMGR, Capability, iomgr, CapIOManager *);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(TASK_CAP, Task, cap, Capability *);
OFFSET(SYNC_OTHER_VALUE, SYNC_OTHER);
OFFSET(SYNC_SIZE, sizeof(PendingSync));
#endif
