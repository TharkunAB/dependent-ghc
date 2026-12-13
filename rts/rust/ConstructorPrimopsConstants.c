#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"
#include "rts/RtsToHsIface.h"

/* Measure constructor fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
FIELD(MUTVAR_VALUE, StgMutVar, var, StgClosure *);
FIELD(MVAR_HEAD, StgMVar, head, StgMVarTSOQueue *);
FIELD(MVAR_TAIL, StgMVar, tail, StgMVarTSOQueue *);
FIELD(MVAR_VALUE, StgMVar, value, StgClosure *);
FIELD(TVAR_CURRENT, StgTVar, current_value, StgClosure *);
FIELD(TVAR_FIRST_WATCH, StgTVar, first_watch_queue_entry, StgTVarWatchQueue *);
FIELD(TVAR_UPDATES, StgTVar, num_updates, StgInt);
FIELD(BCO_INSTRS, StgBCO, instrs, StgArrBytes *);
FIELD(BCO_LITERALS, StgBCO, literals, StgArrBytes *);
FIELD(BCO_PTRS, StgBCO, ptrs, StgMutArrPtrs *);
FIELD(BCO_ARITY, StgBCO, arity, StgHalfWord);
FIELD(BCO_SIZE, StgBCO, size, StgHalfWord);
FIELD(BCO_BITMAP, StgBCO, bitmap[0], StgWord);
FIELD(ARR_BYTES, StgArrBytes, bytes, StgWord);
OFFSET(ARR_HEADER, sizeof(StgArrBytes));
OFFSET(MUTVAR_SIZE, sizeof(StgMutVar));
OFFSET(MVAR_SIZE, sizeof(StgMVar));
OFFSET(TVAR_SIZE, sizeof(StgTVar));
OFFSET(BCO_HEADER, sizeof(StgBCO));
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(RET_SMALL_TYPE, RET_SMALL);
