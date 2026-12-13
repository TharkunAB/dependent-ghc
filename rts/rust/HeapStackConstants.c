#include "ClosureLayout.h"
#include "Capability.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"

/* Note [Heap check layout by RTS way]
 * ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
 * The native entries use these offsets to inspect the active nursery.
 * Hadrian compiles this probe with the selected RTS way.
 * The probe object is not linked into the Rust RTS.
 */
FIELD(NURSERY_LINK, bdescr, link, bdescr *);
FIELD(TSO_FLAGS, StgTSO, flags, StgWord32);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
FIELD(CAP_CONTEXT_SWITCH, Capability, context_switch, int);
FIELD(CAP_INTERRUPT, Capability, interrupt, int);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
OFFSET(BLOCK_SIZE, BLOCK_SIZE);
OFFSET(TSO_ALLOC_LIMIT_FLAG, TSO_ALLOC_LIMIT);
OFFSET(THREAD_RUN_GHC, ThreadRunGHC);
OFFSET(THREAD_INTERPRET, ThreadInterpret);
OFFSET(HEAP_OVERFLOW, HeapOverflow);
OFFSET(STACK_OVERFLOW, StackOverflow);
OFFSET(THREAD_YIELDING, ThreadYielding);
