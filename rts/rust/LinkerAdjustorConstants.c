#include "ClosureLayout.h"
#include <sys/mman.h>
#include "linker/MMap.h"
#include "adjustor/AdjustorPool.h"

FIELD(FLAGS_LINKER_MEM_BASE, RTS_FLAGS, MiscFlags.linkerMemBase, StgWord);
#if !defined(MAP_32BIT)
#error The native x86-64 Linux linker requires MAP_32BIT.
#endif
OFFSET(LINKER_DEFAULT_BASE, 0);
OFFSET(ADJUSTOR_CONTEXT_BYTES, sizeof(struct AdjustorContext));
OFFSET(ADJUSTOR_TEMPLATE_BYTES, sizeof(struct AdjustorTemplate));
OFFSET(MUTEX_BYTES, sizeof(Mutex));
OFFSET(MUTEX_ALIGN, _Alignof(Mutex));
