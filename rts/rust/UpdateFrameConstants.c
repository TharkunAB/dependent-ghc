#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/Block.h"

/* Measure the fields used by native update return frames. */
FIELD(UPDATEE, StgUpdateFrame, updatee, StgClosure *);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
#if defined(DEBUG)
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
#endif
FIELD(INDIRECTEE, StgInd, indirectee, StgClosure *);
FIELD(CLOSURE_INFO, StgClosure, header.info, const StgInfoTable *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(MBLOCK_SHIFT, MBLOCK_SHIFT);
OFFSET(BLOCK_SHIFT, BLOCK_SHIFT);
OFFSET(BDESCR_SHIFT, BDESCR_SHIFT);
