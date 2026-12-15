#include "ClosureLayout.h"

/* Measure mutable-closure fields for the selected RTS way. */
FIELD(MUTVAR_INFO, StgMutVar, header.info, const StgInfoTable *);
FIELD(MUTVAR_VALUE, StgMutVar, var, StgClosure *);
FIELD(MVAR_VALUE, StgMVar, value, StgClosure *);
