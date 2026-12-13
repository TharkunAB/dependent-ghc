#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsFlags.h"
#include "sm/GC.h"
#include "sm/GCThread.h"
#include "sm/Storage.h"

#if !defined(THREADED_RTS)
#error Native GC worker requires the threaded RTS.
#endif

FIELD(CAP_NO, Capability, no, uint32_t);
FIELD(GCT_ID, gc_thread, id, OSThreadId);
FIELD(GCT_WAKEUP, gc_thread, wakeup, StgWord);
FIELD(GCT_EVAC_GEN, gc_thread, evac_gen_no, uint32_t);
FIELD(GCT_THREAD_INDEX, gc_thread, thread_index, uint32_t);
FIELD(GCT_STATIC_OBJECTS, gc_thread, static_objects, StgClosure *);
FIELD(GCT_ANY_WORK, gc_thread, any_work, StgWord);
FIELD(WS_TODO_Q, gen_workspace, todo_q, WSDeque *);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
OFFSET(GCT_GENS, offsetof(gc_thread, gens));
OFFSET(WORKSPACE_BYTES, sizeof(gen_workspace));
OFFSET(GC_THREAD_STANDING_BY_VALUE, GC_THREAD_STANDING_BY);
OFFSET(GC_THREAD_WAITING_TO_CONTINUE_VALUE, GC_THREAD_WAITING_TO_CONTINUE);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
GHC_STATIC_ASSERT(sizeof(OSThreadId) == sizeof(size_t),
                  "Native GC worker thread ID size changed");
