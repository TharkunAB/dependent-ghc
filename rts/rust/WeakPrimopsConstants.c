#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/InfoTables.h"

/* Measure weak object fields for the selected RTS way. */
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(WEAK_INFO, StgWeak, header.info, const StgInfoTable *);
FIELD(WEAK_CFINALIZERS, StgWeak, cfinalizers, StgClosure *);
FIELD(WEAK_KEY, StgWeak, key, StgClosure *);
FIELD(WEAK_VALUE, StgWeak, value, StgClosure *);
FIELD(WEAK_FINALIZER, StgWeak, finalizer, StgClosure *);
FIELD(WEAK_LINK, StgWeak, link, StgWeak *);
FIELD(CFINALIZER_INFO, StgCFinalizerList, header.info, const StgInfoTable *);
FIELD(CFINALIZER_LINK, StgCFinalizerList, link, StgClosure *);
FIELD(CFINALIZER_FPTR, StgCFinalizerList, fptr, void *);
FIELD(CFINALIZER_PTR, StgCFinalizerList, ptr, void *);
FIELD(CFINALIZER_EPTR, StgCFinalizerList, eptr, void *);
FIELD(CFINALIZER_FLAG, StgCFinalizerList, flag, StgWord);
FIELD(CAP_WEAK_HD, Capability, weak_ptr_list_hd, StgWeak *);
FIELD(CAP_WEAK_TL, Capability, weak_ptr_list_tl, StgWeak *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(WEAK_BYTES, sizeof(StgWeak));
OFFSET(CFINALIZER_BYTES, sizeof(StgCFinalizerList));
OFFSET(CON_INFO_TABLE_BYTES, sizeof(StgConInfoTable));
OFFSET(CONSTR_TYPE, CONSTR);
OFFSET(SPIN_COUNT_VALUE, SPIN_COUNT);
OFFSET(RET_SMALL_TYPE, RET_SMALL);
