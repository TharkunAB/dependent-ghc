#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/NonMoving.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving mark fixpoint requires threaded tables-next-to-code RTS.
#endif

FIELD(GEN_THREADS, generation, threads, StgTSO *);
FIELD(GEN_WEAK_LIST, generation, weak_ptr_list, StgWeak *);
FIELD(WEAK_INFO, StgWeak, header.info, const StgInfoTable *);
FIELD(WEAK_LINK, StgWeak, link, StgWeak *);
FIELD(WEAK_KEY, StgWeak, key, StgClosure *);
FIELD(WEAK_VALUE, StgWeak, value, StgClosure *);
FIELD(WEAK_FINALIZER, StgWeak, finalizer, StgClosure *);
FIELD(WEAK_CFINALIZERS, StgWeak, cfinalizers, StgClosure *);
FIELD(TSO_GLOBAL_LINK, StgTSO, global_link, StgTSO *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(HEAP_BEGIN, struct mblock_address_range, begin, StgWord);
FIELD(HEAP_END, struct mblock_address_range, end, StgWord);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(THREAD_KILLED_VALUE, ThreadKilled);
OFFSET(THREAD_COMPLETE_VALUE, ThreadComplete);
