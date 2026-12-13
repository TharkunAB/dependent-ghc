#include "ClosureLayout.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS)
#error Native marked evacuation requires the threaded RTS.
#endif

FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_BITMAP, bdescr, u.bitmap, StgWord *);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
