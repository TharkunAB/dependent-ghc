#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/GC.h"
#include "rts/RtsToHsIface.h"

/* Measure byte-array and block fields for the selected RTS way. */
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_CURRENT_ALLOC, StgRegTable, rCurrentAlloc, bdescr *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(ARR_BYTES, StgArrBytes, bytes, StgWord);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(CAP_PINNED_BLOCK, Capability, pinned_object_block, bdescr *);
FIELD(FLAGS_ZERO_ON_GC, RTS_FLAGS, DebugFlags.zero_on_gc, bool);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
OFFSET(ARR_HEADER, sizeof(StgArrBytes));
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(BDESCR_BYTES, sizeof(bdescr));
OFFSET(BF_PINNED_VALUE, BF_PINNED);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
