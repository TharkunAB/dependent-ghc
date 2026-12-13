#include "ClosureLayout.h"
#include "sm/GC.h"
#include "sm/GCThread.h"


FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_BITMAP, bdescr, u.bitmap, StgWord *);
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(BD_BACK, bdescr, u.back, bdescr *);
OFFSET(BLOCK_MASK_VALUE, BLOCK_MASK);
