#include "ClosureLayout.h"
#include "Capability.h"

FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(MUTVAR_INFO, StgMutVar, header.info, const StgInfoTable *);
FIELD(MUTVAR_VALUE, StgMutVar, var, StgClosure *);
FIELD(THUNK_INFO, StgThunk, header.info, const StgInfoTable *);
FIELD(THUNK_PAYLOAD_0, StgThunk, payload[0], StgClosure *);
FIELD(THUNK_PAYLOAD_1, StgThunk, payload[1], StgClosure *);
OFFSET(THUNK_ONE_BYTES, sizeof(StgThunkHeader) + sizeof(StgWord));
OFFSET(THUNK_TWO_BYTES, sizeof(StgThunkHeader) + 2 * sizeof(StgWord));
OFFSET(RET_SMALL_TYPE, RET_SMALL);
OFFSET(GC_FRAME_BITMAP, MK_SMALL_BITMAP(3, 4));
