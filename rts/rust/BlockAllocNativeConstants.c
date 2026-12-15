#include "ClosureLayout.h"
#include "rts/storage/Block.h"

/* Measure descriptors and groups in the native RTS. */
OFFSET(BDESCR_BYTES, sizeof(bdescr));
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
FIELD(BD_GEN, bdescr, gen, generation *);
FIELD(BD_GEN_NO, bdescr, gen_no, StgWord16);
FIELD(BD_DEST_NO, bdescr, dest_no, StgWord16);
FIELD(BD_NODE, bdescr, node, StgWord16);
FIELD(BD_FLAGS, bdescr, flags, StgWord16);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(FIRST_BLOCK_BYTES, FIRST_BLOCK_OFF);
OFFSET(BLOCKS_PER_MBLOCK_VALUE, BLOCKS_PER_MBLOCK);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(MAX_NUMA_NODES_VALUE, MAX_NUMA_NODES);
