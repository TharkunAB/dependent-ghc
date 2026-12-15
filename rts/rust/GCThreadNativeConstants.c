#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/GCThread.h"
#include "sm/NonMoving.h"

/* Measure GC thread and workspace fields for the selected native RTS way. */
OFFSET(GCT_BYTES, sizeof(gc_thread));
OFFSET(GCT_ALIGNMENT, _Alignof(gc_thread));
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
OFFSET(WORKSPACE_ALIGNMENT, _Alignof(gen_workspace));
OFFSET(GC_MAX_GENERATIONS_VALUE, GC_MAX_GENERATIONS);
FIELD(GCT_CAP, gc_thread, cap, Capability *);
FIELD(GCT_THREAD_INDEX, gc_thread, thread_index, uint32_t);
FIELD(GCT_FREE_BLOCKS, gc_thread, free_blocks, bdescr *);
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(GCT_SCAVENGED_STATIC_OBJECTS, gc_thread, scavenged_static_objects, StgClosure *);
FIELD(GCT_MUT_LISTS, gc_thread, mut_lists, bdescr **);
FIELD(GCT_EAGER_PROMOTION, gc_thread, eager_promotion, bool);
#if defined(THREADED_RTS)
FIELD(GCT_WAKEUP, gc_thread, wakeup, StgWord);
#endif
FIELD(WS_GEN, gen_workspace, gen, generation *);
FIELD(WS_MY_GCT, gen_workspace, my_gct, gc_thread *);
FIELD(WS_TODO_BD, gen_workspace, todo_bd, bdescr *);
FIELD(WS_TODO_FREE, gen_workspace, todo_free, StgPtr);
FIELD(WS_TODO_LIM, gen_workspace, todo_lim, StgPtr);
FIELD(WS_TODO_SEG, gen_workspace, todo_seg, struct NonmovingSegment *);
FIELD(WS_TODO_Q, gen_workspace, todo_q, WSDeque *);
FIELD(WS_TODO_OVERFLOW, gen_workspace, todo_overflow, bdescr *);
FIELD(WS_N_TODO_OVERFLOW, gen_workspace, n_todo_overflow, uint32_t);
FIELD(WS_TODO_LARGE_OBJECTS, gen_workspace, todo_large_objects, bdescr *);
FIELD(WS_PART_LIST, gen_workspace, part_list, bdescr *);
FIELD(WS_SCAVD_LIST, gen_workspace, scavd_list, bdescr *);
FIELD(WSDEQUE_TOP, WSDeque, top, StgInt);
FIELD(WSDEQUE_BOTTOM, WSDeque, bottom, StgInt);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(GEN_TO, generation, to, generation *);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(GEN_BYTES, sizeof(generation));
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
OFFSET(BF_EVACUATED_VALUE, BF_EVACUATED);
OFFSET(GC_THREAD_INACTIVE_VALUE, GC_THREAD_INACTIVE);
GHC_STATIC_ASSERT((uintptr_t)END_NONMOVING_TODO_LIST == 1,
                  "Non-moving todo list sentinel changed");
OFFSET(END_NONMOVING_TODO_VALUE, 1);
OFFSET(MUTEX_BYTES, sizeof(Mutex));
OFFSET(MUTEX_ALIGNMENT, _Alignof(Mutex));
OFFSET(CONDITION_BYTES, sizeof(Condition));
OFFSET(CONDITION_ALIGNMENT, _Alignof(Condition));
#if defined(THREADED_RTS)
OFFSET(SPINLOCK_BYTES, sizeof(SpinLock));
OFFSET(SPINLOCK_ALIGNMENT, _Alignof(SpinLock));
#endif
