#include "ClosureLayout.h"
#include "Capability.h"

/* Measure thread label fields for the selected RTS way. */
FIELD(CAP_CCCS, Capability, r.rCCCS, CostCentreStack *);
FIELD(TSO_LABEL, StgTSO, label, StgArrBytes *);
OFFSET(ARR_PAYLOAD, offsetof(StgArrBytes, payload));
