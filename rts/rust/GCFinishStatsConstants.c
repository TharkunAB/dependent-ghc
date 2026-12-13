#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native GC statistics adapter requires threaded tables-next-to-code RTS.
#endif

FIELD(GCT_ANY_WORK, gc_thread, any_work, StgWord);
FIELD(GCT_SCAV_FIND_WORK, gc_thread, scav_find_work, StgWord);
FIELD(GCT_MAX_TODO_OVERFLOW, gc_thread, max_n_todo_overflow, StgWord);
OFFSET(BLOCK_WORDS, BLOCK_SIZE_W);
