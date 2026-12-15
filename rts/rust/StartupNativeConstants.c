#include "ClosureLayout.h"
#include "Capability.h"
#include "RtsAPI.h"
#include "sm/Storage.h"
#include "rts/RtsToHsIface.h"
#include <errno.h>
#include <fcntl.h>
#include <locale.h>

/* Measure startup fields for the selected native RTS way. */
OFFSET(CONFIG_BYTES, sizeof(RtsConfig));
FIELD(CONFIG_RTS_OPTIONS_ENABLED, RtsConfig, rts_opts_enabled, RtsOptsEnabledEnum);
FIELD(CONFIG_KEEP_CAFS, RtsConfig, keep_cafs, HsBool);
FIELD(CONFIG_DEFAULTS_HOOK, RtsConfig, defaultsHook, void (*)(void));
FIELD(CONFIG_ON_EXIT_HOOK, RtsConfig, onExitHook, void (*)(void));
FIELD(FLAGS_GENERATIONS, RTS_FLAGS, GcFlags.generations, uint32_t);
FIELD(FLAGS_INSTALL_SIGNALS, RTS_FLAGS, MiscFlags.install_signal_handlers, bool);
FIELD(FLAGS_TRACE_TICKY, RTS_FLAGS, TraceFlags.ticky, bool);
FIELD(FLAGS_SHOW_TICKY, RTS_FLAGS, TickyFlags.showTickyStats, bool);
FIELD(FLAGS_TICKY_FILE, RTS_FLAGS, TickyFlags.tickyFile, FILE *);
FIELD(CAP_WEAK_PTR_LIST_HD, Capability, weak_ptr_list_hd, StgWeak *);
FIELD(CAP_CURRENT_NURSERY, Capability, r.rCurrentNursery, bdescr *);
FIELD(CAP_CURRENT_ALLOC, Capability, r.rCurrentAlloc, bdescr *);
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(GEN_WEAK_PTR_LIST, generation, weak_ptr_list, StgWeak *);
OFFSET(GEN_BYTES, sizeof(generation));
FIELD(FLAGS_USE_NONMOVING, RTS_FLAGS, GcFlags.useNonmoving, bool);
OFFSET(MUTEX_BYTES, sizeof(Mutex));
OFFSET(MUTEX_ALIGNMENT, _Alignof(Mutex));
FIELD(IFACE_RUN_IO, HsIface, runIO_closure, StgClosure *);
FIELD(IFACE_RUN_NON_IO, HsIface, runNonIO_closure, StgClosure *);
FIELD(IFACE_FLUSH_HANDLES, HsIface, flushStdHandles_closure, StgClosure *);
FIELD(IFACE_RUN_FINALIZERS, HsIface, runFinalizzerBatch_closure, StgClosure *);
FIELD(IFACE_STACK_OVERFLOW, HsIface, stackOverflow_closure, StgClosure *);
FIELD(IFACE_HEAP_OVERFLOW, HsIface, heapOverflow_closure, StgClosure *);
FIELD(IFACE_UNPACK_CSTRING, HsIface, unpackCString_closure, StgClosure *);
FIELD(IFACE_BLOCKED_MVAR, HsIface, blockedIndefinitelyOnMVar_closure, StgClosure *);
FIELD(IFACE_NON_TERMINATION, HsIface, nonTermination_closure, StgClosure *);
FIELD(IFACE_BLOCKED_STM, HsIface, blockedIndefinitelyOnSTM_closure, StgClosure *);
FIELD(IFACE_ALLOC_LIMIT, HsIface, allocationLimitExceeded_closure, StgClosure *);
FIELD(IFACE_CANNOT_COMPACT_FUNCTION, HsIface, cannotCompactFunction_closure, StgClosure *);
FIELD(IFACE_CANNOT_COMPACT_PINNED, HsIface, cannotCompactPinned_closure, StgClosure *);
FIELD(IFACE_CANNOT_COMPACT_MUTABLE, HsIface, cannotCompactMutable_closure, StgClosure *);
FIELD(IFACE_NESTED_ATOMICALLY, HsIface, nestedAtomically_closure, StgClosure *);
FIELD(IFACE_UNDERFLOW, HsIface, underflowException_closure, StgClosure *);
FIELD(IFACE_OVERFLOW, HsIface, overflowException_closure, StgClosure *);
FIELD(IFACE_DIV_ZERO, HsIface, divZZeroException_closure, StgClosure *);
FIELD(IFACE_RUN_SPARKS, HsIface, runSparks_closure, StgClosure *);
FIELD(IFACE_ENSURE_IOMGR, HsIface, ensureIOManagerIsRunning_closure, StgClosure *);
FIELD(IFACE_INTERRUPT_IOMGR, HsIface, interruptIOManager_closure, StgClosure *);
FIELD(IFACE_IOMGR_CAP_CHANGED, HsIface, ioManagerCapabilitiesChanged_closure, StgClosure *);
FIELD(IFACE_RUN_HANDLERS, HsIface, runHandlersPtr_closure, StgClosure *);
FIELD(IFACE_ABSENT_SUM, HsIface, absentSumFieldError_closure, StgClosure *);
FIELD(IFACE_ALLOC_HANDLER, HsIface, runAllocationLimitHandler_closure, StgClosure *);
OFFSET(LC_CTYPE_VALUE, LC_CTYPE);
OFFSET(F_GETFD_VALUE, F_GETFD);
OFFSET(O_RDONLY_VALUE, O_RDONLY);
OFFSET(O_WRONLY_VALUE, O_WRONLY);
OFFSET(EBADF_VALUE, EBADF);
OFFSET(EINTR_VALUE, EINTR);
OFFSET(RTS_OPTIONS_ALL_VALUE, RtsOptsAll);
#if RTS_LINKER_USE_MMAP
OFFSET(LINKER_MMAP_ENABLED, 1);
#else
OFFSET(LINKER_MMAP_ENABLED, 0);
#endif
#if defined(TRACING)
OFFSET(TRACING_ENABLED, 1);
#else
OFFSET(TRACING_ENABLED, 0);
#endif
#if defined(PROFILING)
OFFSET(PROFILING_ENABLED, 1);
#else
OFFSET(PROFILING_ENABLED, 0);
#endif
#if defined(TICKY_TICKY)
OFFSET(TICKY_ENABLED, 1);
#else
OFFSET(TICKY_ENABLED, 0);
#endif
#if defined(DEBUG)
OFFSET(DEBUG_ENABLED, 1);
#else
OFFSET(DEBUG_ENABLED, 0);
#endif
#if defined(RTS_USER_SIGNALS)
OFFSET(USER_SIGNALS_ENABLED, 1);
#else
OFFSET(USER_SIGNALS_ENABLED, 0);
#endif
