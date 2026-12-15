#include "ClosureLayout.h"
#include "rts/storage/Block.h"
#include "rts/storage/GC.h"
#include <unistd.h>

/* Measure the flags layout with the headers and defines of each RTS way. */
OFFSET(FLAGS_SIZE, sizeof(RTS_FLAGS));
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(MBLOCK_BYTES, MBLOCK_SIZE);
OFFSET(GC_MAX_GENERATIONS_VALUE, GC_MAX_GENERATIONS);
OFFSET(SC_PHYS_PAGES, _SC_PHYS_PAGES);
#if defined(HAVE_PREEMPTION)
OFFSET(HAVE_PREEMPTION_VALUE, 1);
#else
OFFSET(HAVE_PREEMPTION_VALUE, 0);
#endif

FIELD(GC_MAX_STACK, RTS_FLAGS, GcFlags.maxStkSize, uint32_t);
FIELD(GC_INITIAL_STACK, RTS_FLAGS, GcFlags.initialStkSize, uint32_t);
FIELD(GC_STACK_CHUNK, RTS_FLAGS, GcFlags.stkChunkSize, uint32_t);
FIELD(GC_STACK_BUFFER, RTS_FLAGS, GcFlags.stkChunkBufferSize, uint32_t);
FIELD(GC_MIN_ALLOC, RTS_FLAGS, GcFlags.minAllocAreaSize, uint32_t);
FIELD(GC_MAX_HEAP, RTS_FLAGS, GcFlags.maxHeapSize, uint32_t);
FIELD(GC_LARGE_ALLOC_LIM, RTS_FLAGS, GcFlags.largeAllocLim, uint32_t);
FIELD(GC_GIVE_STATS, RTS_FLAGS, GcFlags.giveStats, uint32_t);
FIELD(GC_NURSERY_CHUNK, RTS_FLAGS, GcFlags.nurseryChunkSize, int32_t);
FIELD(GC_MIN_OLD, RTS_FLAGS, GcFlags.minOldGenSize, uint32_t);
FIELD(GC_HEAP_SUGGESTION, RTS_FLAGS, GcFlags.heapSizeSuggestion, uint32_t);
FIELD(GC_HEAP_SUGGESTION_AUTO, RTS_FLAGS, GcFlags.heapSizeSuggestionAuto, bool);
FIELD(GC_HEAP_LIMIT_GRACE, RTS_FLAGS, GcFlags.heapLimitGrace, StgWord);
FIELD(GC_PC_FREE, RTS_FLAGS, GcFlags.pcFreeHeap, double);
FIELD(GC_OLD_GEN_FACTOR, RTS_FLAGS, GcFlags.oldGenFactor, double);
FIELD(GC_RETURN_DECAY, RTS_FLAGS, GcFlags.returnDecayFactor, double);
FIELD(GC_DENSE_ALLOCATORS, RTS_FLAGS, GcFlags.nonmovingDenseAllocatorCount, uint16_t);
FIELD(GC_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(GC_SQUEEZE, RTS_FLAGS, GcFlags.squeezeUpdFrames, bool);
FIELD(GC_COMPACT_THRESHOLD, RTS_FLAGS, GcFlags.compactThreshold, double);
FIELD(GC_IDLE_DELAY, RTS_FLAGS, GcFlags.idleGCDelayTime, Time);
FIELD(GC_INTER_IDLE_WAIT, RTS_FLAGS, GcFlags.interIdleGCWait, Time);
FIELD(GC_DO_IDLE, RTS_FLAGS, GcFlags.doIdleGC, bool);
FIELD(GC_USE_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
FIELD(GC_ALLOC_LIMIT_GRACE, RTS_FLAGS, GcFlags.allocLimitGrace, StgWord);
FIELD(GC_NUMA_MASK, RTS_FLAGS, GcFlags.numaMask, StgWord);
FIELD(GC_ADDRESS_SPACE, RTS_FLAGS, GcFlags.addressSpaceSize, StgWord64);
FIELD(CONC_CONTEXT_TIME, RTS_FLAGS, ConcFlags.ctxtSwitchTime, Time);
FIELD(CONC_CONTEXT_TICKS, RTS_FLAGS, ConcFlags.ctxtSwitchTicks, int);
FIELD(MISC_TICK_TIME, RTS_FLAGS, MiscFlags.tickInterval, Time);
FIELD(MISC_SIGNALS, RTS_FLAGS, MiscFlags.install_signal_handlers, bool);
FIELD(MISC_SEH, RTS_FLAGS, MiscFlags.install_seh_handlers, bool);
FIELD(MISC_STACK_TRACE, RTS_FLAGS, MiscFlags.generate_stack_trace, bool);
FIELD(MISC_IO_WORKERS, RTS_FLAGS, MiscFlags.numIoWorkerThreads, uint32_t);
FIELD(PROF_HEAP_INTERVAL, RTS_FLAGS, ProfFlags.heapProfileInterval, Time);
FIELD(PROF_HEAP_TICKS, RTS_FLAGS, ProfFlags.heapProfileIntervalTicks, uint32_t);
FIELD(PROF_START_HEAP, RTS_FLAGS, ProfFlags.startHeapProfileAtStartup, bool);
FIELD(PROF_START_TIME, RTS_FLAGS, ProfFlags.startTimeProfileAtStartup, bool);
FIELD(PROF_MAX_RETAINERS, RTS_FLAGS, ProfFlags.maxRetainerSetSize, uint32_t);
FIELD(PROF_CCS_LENGTH, RTS_FLAGS, ProfFlags.ccsLength, uint32_t);
FIELD(PAR_CAPABILITIES, RTS_FLAGS, ParFlags.nCapabilities, uint32_t);
FIELD(PAR_MIGRATE, RTS_FLAGS, ParFlags.migrate, bool);
FIELD(PAR_SPARKS, RTS_FLAGS, ParFlags.maxLocalSparks, uint32_t);
FIELD(PAR_GC, RTS_FLAGS, ParFlags.parGcEnabled, bool);
FIELD(PAR_BALANCE, RTS_FLAGS, ParFlags.parGcLoadBalancingEnabled, bool);
FIELD(PAR_BALANCE_GEN, RTS_FLAGS, ParFlags.parGcLoadBalancingGen, uint32_t);
FIELD(HPC_WRITE, RTS_FLAGS, HpcFlags.writeTixFile, bool);
FIELD(HPC_READ, RTS_FLAGS, HpcFlags.readTixFile, HPC_READ_FILE);
