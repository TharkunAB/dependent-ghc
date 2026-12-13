#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "RtsFlags.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native block scanner requires threaded tables-next-to-code RTS.
#endif

OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
FIELD(GCT_SCAN_BD, gc_thread, scan_bd, bdescr *);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
FIELD(GCT_FAILED_TO_EVAC, gc_thread, failed_to_evac, bool);
FIELD(GCT_COPIED, gc_thread, copied, StgWord);
FIELD(GCT_SCANNED, gc_thread, scanned, StgWord);
FIELD(WS_TODO_BD, gen_workspace, todo_bd, bdescr *);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_SCAN, bdescr, u.scan, StgPtr);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
OFFSET(INFO_TYPE_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, type));
OFFSET(INFO_PTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.ptrs));
OFFSET(INFO_NPTRS_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, layout.payload.nptrs));
OFFSET(HEADER_WORDS, sizeofW(StgClosure));
OFFSET(THUNK_HEADER_WORDS, sizeofW(StgThunk));
OFFSET(IND_WORDS, sizeofW(StgInd));
OFFSET(IND_INDIRECTEE, offsetof(StgInd, indirectee));
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(TYPE_FUN, FUN);
OFFSET(TYPE_FUN_0_1, FUN_0_1);
OFFSET(TYPE_FUN_1_0, FUN_1_0);
OFFSET(TYPE_FUN_1_1, FUN_1_1);
OFFSET(TYPE_FUN_2_0, FUN_2_0);
OFFSET(TYPE_FUN_0_2, FUN_0_2);
OFFSET(TYPE_CONSTR, CONSTR);
OFFSET(TYPE_CONSTR_NOCAF, CONSTR_NOCAF);
OFFSET(TYPE_CONSTR_0_1, CONSTR_0_1);
OFFSET(TYPE_CONSTR_1_0, CONSTR_1_0);
OFFSET(TYPE_CONSTR_1_1, CONSTR_1_1);
OFFSET(TYPE_CONSTR_2_0, CONSTR_2_0);
OFFSET(TYPE_CONSTR_0_2, CONSTR_0_2);
OFFSET(TYPE_THUNK, THUNK);
OFFSET(TYPE_THUNK_0_1, THUNK_0_1);
OFFSET(TYPE_THUNK_1_0, THUNK_1_0);
OFFSET(TYPE_THUNK_1_1, THUNK_1_1);
OFFSET(TYPE_THUNK_2_0, THUNK_2_0);
OFFSET(TYPE_THUNK_0_2, THUNK_0_2);
OFFSET(TYPE_WEAK, WEAK);
OFFSET(TYPE_PRIM, PRIM);
OFFSET(TYPE_BLACKHOLE, BLACKHOLE);
