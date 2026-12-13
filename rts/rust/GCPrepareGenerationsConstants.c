#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native generation preparation requires threaded tables-next-to-code RTS.
#endif

FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_SAVED_MUT_LISTS, Capability, saved_mut_lists, bdescr **);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(GEN_OLD_THREADS, generation, old_threads, StgTSO *);
FIELD(GEN_BLOCKS, generation, blocks, bdescr *);
FIELD(GEN_N_BLOCKS, generation, n_blocks, memcount);
FIELD(GEN_N_WORDS, generation, n_words, memcount);
FIELD(GEN_OLD_BLOCKS, generation, old_blocks, bdescr *);
FIELD(GEN_N_OLD_BLOCKS, generation, n_old_blocks, memcount);
FIELD(GEN_LIVE_ESTIMATE, generation, live_estimate, memcount);
FIELD(GEN_LARGE_OBJECTS, generation, large_objects, bdescr *);
FIELD(GEN_COMPACT_OBJECTS, generation, compact_objects, bdescr *);
FIELD(GEN_SCAVENGED_LARGE, generation, scavenged_large_objects, bdescr *);
FIELD(GEN_N_SCAVENGED_LARGE, generation, n_scavenged_large_blocks, memcount);
FIELD(GEN_LIVE_COMPACT, generation, live_compact_objects, bdescr *);
FIELD(GEN_N_LIVE_COMPACT, generation, n_live_compact_blocks, memcount);
FIELD(GEN_MARK, generation, mark, int);
FIELD(GEN_BITMAP, generation, bitmap, bdescr *);
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
FIELD(WS_PART_LIST, gen_workspace, part_list, bdescr *);
FIELD(WS_N_PART_BLOCKS, gen_workspace, n_part_blocks, StgWord);
FIELD(WS_N_PART_WORDS, gen_workspace, n_part_words, StgWord);
FIELD(WS_SCAVD_LIST, gen_workspace, scavd_list, bdescr *);
FIELD(WS_TODO_BD, gen_workspace, todo_bd, bdescr *);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_BITMAP, bdescr, u.bitmap, StgWord *);
FIELD(BDESC_BLOCKS, bdescr, blocks, StgWord32);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
FIELD(FLAGS_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
OFFSET(BF_MARKED_VALUE, BF_MARKED);
OFFSET(BF_FRAGMENTED_VALUE, BF_FRAGMENTED);
OFFSET(BF_SWEPT_VALUE, BF_SWEPT);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(GEN_BYTES, sizeof(generation));
