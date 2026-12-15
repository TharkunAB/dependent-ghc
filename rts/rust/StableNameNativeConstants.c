#include "ClosureLayout.h"
#include "Capability.h"
#include "StableName.h"
#include "rts/storage/GC.h"

/* Measure stable-name entries and closure fields. */
OFFSET(SN_ENTRY_BYTES, sizeof(snEntry));
FIELD(SN_ADDR, snEntry, addr, StgPtr);
FIELD(SN_OLD, snEntry, old, StgPtr);
FIELD(SN_OBJ, snEntry, sn_obj, StgClosure *);
OFFSET(MUTEX_BYTES, sizeof(Mutex));
OFFSET(MUTEX_ALIGN, _Alignof(Mutex));
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
OFFSET(STABLE_NAME_WORDS, sizeofW(StgStableName));
FIELD(STABLE_NAME_INDEX, StgStableName, sn, StgWord);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
GHC_STATIC_ASSERT(sizeof(StgWord) == 8 && sizeof(unsigned int) == 4,
                  "Native stable names use the x86-64 ABI");
