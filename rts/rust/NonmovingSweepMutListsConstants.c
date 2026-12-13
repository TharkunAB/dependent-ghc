#include "ClosureLayout.h"
#include "Capability.h"
#include "sm/Storage.h"
#include "sm/GC.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE)
#error Native nonmoving mutable-list sweep requires threaded tables-next-to-code RTS.
#endif

FIELD(CAP_MUT_LISTS, Capability, mut_lists, bdescr **);
FIELD(CAP_NODE, Capability, node, uint32_t);
FIELD(GEN_NO, generation, no, uint32_t);
FIELD(BDESC_START, bdescr, start, StgPtr);
FIELD(BDESC_FREE, bdescr, free, StgPtr);
FIELD(BDESC_LINK, bdescr, link, bdescr *);
