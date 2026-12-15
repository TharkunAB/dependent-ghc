#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving copy allocation requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_CAP, gc_thread, cap, Capability *);
FIELD(GCT_COPIED, gc_thread, copied, StgWord);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(WS_TODO_LIM, gen_workspace, todo_lim, StgPtr);
FIELD(WS_TODO_LARGE, gen_workspace, todo_large_objects, bdescr *);
FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_TO, generation, to, generation *);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BACK, bdescr, u.back, bdescr *);
FIELD(BDESC_GEN, bdescr, gen, generation *);
FIELD(BDESC_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BDESC_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BF_LARGE_VALUE, BF_LARGE);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
