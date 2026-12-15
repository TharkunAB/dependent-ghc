#include "ClosureLayout.h"
#include "Capability.h"
#include "Task.h"

FIELD(TASK_PREFERRED, Task, preferred_capability, int);
FIELD(TASK_CAP, Task, cap, Capability *);
#if defined(THREADED_RTS)
FIELD(CAP_LOCK, Capability, lock, Mutex);
FIELD(CAP_RUNNING_TASK, Capability, running_task, Task *);
FIELD(CAP_PUT_MVARS, Capability, putMVars, PutMVar *);
#else
OFFSET(CAP_LOCK, 0);
OFFSET(CAP_RUNNING_TASK, 0);
OFFSET(CAP_PUT_MVARS, 0);
#endif
