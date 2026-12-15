#include "ClosureLayout.h"
#include "rts/storage/Block.h"
#include "rts/storage/HeapAlloc.h"

/* Measure the native megablock and RTS flag layout. */
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(MBLOCK_MASK_VALUE, MBLOCK_MASK);
OFFSET(HEAP_RANGE_BYTES, sizeof(struct mblock_address_range));
FIELD(FLAGS_ADDRESS_SPACE, RTS_FLAGS, GcFlags.addressSpaceSize, StgWord64);
FIELD(FLAGS_HEAP_BASE, RTS_FLAGS, GcFlags.heapBase, StgWord);
