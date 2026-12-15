#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving mark drain requires threaded tables-next-to-code RTS.
#endif

FIELD(QUEUE_BLOCKS, MarkQueue, blocks, bdescr *);
FIELD(QUEUE_TOP, MarkQueue, top, MarkQueueBlock *);
FIELD(BLOCK_HEAD, MarkQueueBlock, head, uint32_t);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(ARRAY_PTRS, StgMutArrPtrs, ptrs, StgWord);
OFFSET(ARRAY_PAYLOAD, offsetof(StgMutArrPtrs, payload));
OFFSET(BLOCK_ENTRIES, offsetof(MarkQueueBlock, entries));
OFFSET(ENTRY_BYTES, sizeof(MarkQueueEnt));
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(MARK_CLOSURE_VALUE, MARK_CLOSURE);
OFFSET(MARK_ARRAY_VALUE, MARK_ARRAY);
