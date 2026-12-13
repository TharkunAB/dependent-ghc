#include "ClosureLayout.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/Storage.h"

#if !defined(THREADED_RTS)
#error Native GC todo allocation requires the threaded RTS.
#endif

FIELD(WS_GEN, gen_workspace, gen, generation *);
FIELD(WS_MY_GCT, gen_workspace, my_gct, gc_thread *);
FIELD(WS_TODO_BD, gen_workspace, todo_bd, bdescr *);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(WS_TODO_LIM, gen_workspace, todo_lim, StgPtr);
FIELD(WS_TODO_Q, gen_workspace, todo_q, WSDeque *);
FIELD(WS_TODO_OVERFLOW, gen_workspace, todo_overflow, bdescr *);
FIELD(WS_N_TODO_OVERFLOW, gen_workspace, n_todo_overflow, uint32_t);
FIELD(WS_SCAVD_LIST, gen_workspace, scavd_list, bdescr *);
FIELD(WS_N_SCAVD_BLOCKS, gen_workspace, n_scavd_blocks, StgWord);
FIELD(WS_N_SCAVD_WORDS, gen_workspace, n_scavd_words, StgWord);
FIELD(GCT_SCAN_BD, gc_thread, scan_bd, bdescr *);
FIELD(GCT_COPIED, gc_thread, copied, StgWord);
FIELD(GCT_MUT_LISTS, gc_thread, mut_lists, bdescr **);
FIELD(GCT_MAX_N_TODO_OVERFLOW, gc_thread, max_n_todo_overflow, StgWord);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_TO, generation, to, generation *);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_SCAN, bdescr, u.scan, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(WORK_UNIT_WORDS_VALUE, WORK_UNIT_WORDS);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
