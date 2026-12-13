#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/NonMovingMark.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native remembered sets require threaded tables-next-to-code RTS.
#endif

FIELD(CAP_UPD_REM_SET, Capability, upd_rem_set, UpdRemSet);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(QUEUE_BLOCKS, MarkQueue, blocks, bdescr *);
FIELD(QUEUE_TOP, MarkQueue, top, MarkQueueBlock *);
FIELD(QUEUE_IS_UPD, MarkQueue, is_upd_rem_set, bool);
OFFSET(QUEUE_PREFETCH, offsetof(MarkQueue, prefetch_queue));
OFFSET(PREFETCH_BYTES, sizeof(((MarkQueue *)0)->prefetch_queue));
FIELD(QUEUE_PREFETCH_HEAD, MarkQueue, prefetch_head, uint8_t);
FIELD(BLOCK_HEAD, MarkQueueBlock, head, uint32_t);
OFFSET(BLOCK_ENTRIES, offsetof(MarkQueueBlock, entries));
OFFSET(ENTRY_BYTES, sizeof(MarkQueueEnt));
FIELD(ENTRY_P, MarkQueueEnt, mark_closure.p, StgClosure *);
FIELD(ENTRY_ORIGIN, MarkQueueEnt, mark_closure.origin, StgClosure **);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
FIELD(BDESC_FLAGS, bdescr, flags, StgWord16);
OFFSET(MARK_QUEUE_BLOCKS_VALUE, MARK_QUEUE_BLOCKS);
OFFSET(MARK_QUEUE_BLOCK_ENTRIES_VALUE, MARK_QUEUE_BLOCK_ENTRIES);
OFFSET(MARK_CLOSURE_VALUE, MARK_CLOSURE);
OFFSET(TAG_MASK_VALUE, TAG_MASK);
OFFSET(BF_NONMOVING_VALUE, BF_NONMOVING);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
OFFSET(BLOCK_TO_DESCR_SHIFT, BLOCK_SHIFT - BDESCR_SHIFT);
OFFSET(HEAP_RANGE_BEGIN, offsetof(struct mblock_address_range, begin));
OFFSET(HEAP_RANGE_END, offsetof(struct mblock_address_range, end));
