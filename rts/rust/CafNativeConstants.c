#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "rts/storage/Closures.h"
#include "rts/storage/GC.h"

/* Measure CAF, blackhole, and generation fields for this native RTS way. */
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(CAP_CURRENT_TSO, Capability, r.rCurrentTSO, StgTSO *);
FIELD(CAF_INFO, StgIndStatic, header.info, const StgInfoTable *);
FIELD(CAF_INDIRECTEE, StgIndStatic, indirectee, StgClosure *);
FIELD(CAF_STATIC_LINK, StgIndStatic, static_link, StgClosure *);
FIELD(CAF_SAVED_INFO, StgIndStatic, saved_info, const StgInfoTable *);
FIELD(BH_INFO, StgInd, header.info, const StgInfoTable *);
FIELD(BH_INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(FLAGS_USE_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
#if defined(THREADED_RTS) && !defined(PROFILING)
FIELD(THUNK_INFO_SRT, StgThunkInfoTable, i.srt, StgSRTField);
OFFSET(THUNK_INFO_BYTES, sizeof(StgThunkInfoTable));
#endif
OFFSET(BH_WORDS, sizeofW(StgInd));
OFFSET(STATIC_LIST_TAG, STATIC_FLAG_LIST);
OFFSET(HIGH_MEM_CAF_CUTOFF, 0x80000000ULL);
#if defined(PROFILING)
FIELD(CAF_PROF_CCS, StgIndStatic, header.prof.ccs, CostCentreStack *);
FIELD(BH_PROF_CCS, StgInd, header.prof.ccs, CostCentreStack *);
FIELD(BH_PROF_HP, StgInd, header.prof.hp, StgWord);
OFFSET(LDV_SHIFT_VALUE, LDV_SHIFT);
OFFSET(LDV_STATE_CREATE_VALUE, LDV_STATE_CREATE);
#endif
#if defined(DEBUG)
OFFSET(DEBUG_ENABLED, 1);
#else
OFFSET(DEBUG_ENABLED, 0);
#endif
