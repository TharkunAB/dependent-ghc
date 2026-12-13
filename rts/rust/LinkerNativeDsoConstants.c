#include "ClosureLayout.h"
#include "rts/ForeignExports.h"
#include <dlfcn.h>
#include <pthread.h>

/* Measure the POSIX dynamic loader ABI for this native RTS way. */
OFFSET(PTHREAD_MUTEX_BYTES, sizeof(pthread_mutex_t));
OFFSET(PTHREAD_MUTEX_ALIGNMENT, _Alignof(pthread_mutex_t));
OFFSET(PTHREAD_ONCE_BYTES, sizeof(pthread_once_t));
OFFSET(RTLD_NOW_VALUE, RTLD_NOW);
OFFSET(RTLD_LAZY_VALUE, RTLD_LAZY);
OFFSET(RTLD_LOCAL_VALUE, RTLD_LOCAL);
OFFSET(FOREIGN_EXPORTS_BYTES, sizeof(struct ForeignExportsList));
FIELD(FOREIGN_EXPORTS_NEXT, struct ForeignExportsList, next, struct ForeignExportsList *);
FIELD(FOREIGN_EXPORTS_COUNT, struct ForeignExportsList, n_entries, int);
FIELD(FOREIGN_EXPORTS_OBJECT, struct ForeignExportsList, oc, struct _ObjectCode *);
FIELD(FOREIGN_EXPORTS_ROOTS, struct ForeignExportsList, stable_ptrs, StgStablePtr **);
