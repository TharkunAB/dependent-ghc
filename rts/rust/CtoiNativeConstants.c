#include "ClosureLayout.h"
#include "Capability.h"
#include "Threads.h"

/* Measure the register table and tuple spill fields for this RTS way. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_L1, StgRegTable, rL1, StgWord64);
FIELD(TSO_TUPLE_SPILL, StgTSO, ctoi_tuple_spill_words, StgWord);
OFFSET(RET_BCO_TYPE, RET_BCO);
