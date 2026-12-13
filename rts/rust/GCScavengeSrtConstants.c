#include "ClosureLayout.h"
#include "sm/Storage.h"
#include "sm/GC.h"
#include "sm/GCThread.h"

#if !defined(THREADED_RTS) || !defined(TABLES_NEXT_TO_CODE) || !defined(USE_INLINE_SRT_FIELD)
#error Native SRT scanning requires threaded 64-bit inline-SRT tables-next-to-code RTS.
#endif

OFFSET(INFO_SRT_BACK, sizeof(StgInfoTable) - offsetof(StgInfoTable, srt));
