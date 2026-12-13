#include "ClosureLayout.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS)
#error Native sequential scavenging requires the threaded RTS.
#endif

OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(GCT_SCAN_BD, gc_thread, scan_bd, bdescr *);
FIELD(GCT_SCAV_FIND_WORK, gc_thread, scav_find_work, StgWord);
FIELD(WS_GEN, gen_workspace, gen, generation *);
FIELD(WS_TODO_SEG, gen_workspace, todo_seg, struct NonmovingSegment *);
FIELD(WS_TODO_BD, gen_workspace, todo_bd, bdescr *);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(WS_TODO_LARGE_OBJECTS, gen_workspace, todo_large_objects, bdescr *);
FIELD(WS_SCAVD_LIST, gen_workspace, scavd_list, bdescr *);
FIELD(WS_N_SCAVD_BLOCKS, gen_workspace, n_scavd_blocks, StgWord);
FIELD(WS_N_SCAVD_WORDS, gen_workspace, n_scavd_words, StgWord);
FIELD(GEN_BLOCKS, generation, blocks, bdescr *);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_SCAN, bdescr, u.scan, StgPtr);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(END_NONMOVING_TODO_VALUE, 1);
