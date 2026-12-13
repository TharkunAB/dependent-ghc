#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native static scanning requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(GCT_SCAVENGED_STATIC, gc_thread, scavenged_static_objects, StgClosure *);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GEN_NO, generation, no, uint32_t);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(INFO_PTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.ptrs));
OFFSET(INFO_NPTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.nptrs));
OFFSET(HEADER_WORDS, sizeofW(StgClosure));
OFFSET(IND_INDIRECTEE, offsetof(StgInd, indirectee));
OFFSET(STATIC_BITS_VALUE, STATIC_BITS);
OFFSET(TYPE_IND_STATIC, IND_STATIC);
OFFSET(TYPE_THUNK_STATIC, THUNK_STATIC);
OFFSET(TYPE_FUN_STATIC, FUN_STATIC);
OFFSET(TYPE_CONSTR, CONSTR);
OFFSET(TYPE_CONSTR_NOCAF, CONSTR_NOCAF);
OFFSET(TYPE_CONSTR_0_1, CONSTR_0_1);
OFFSET(TYPE_CONSTR_1_0, CONSTR_1_0);
OFFSET(TYPE_CONSTR_1_1, CONSTR_1_1);
OFFSET(TYPE_CONSTR_2_0, CONSTR_2_0);
OFFSET(TYPE_CONSTR_0_2, CONSTR_0_2);
