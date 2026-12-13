#include "ClosureLayout.h"
#include "Trace.h"
#include "rts/EventLogWriter.h"
#include <pthread.h>

/* Measure trace fields for the selected native RTS way. */
OFFSET(TRACE_CACHE_BYTES, sizeof(RUNTIME_TRACE_FLAG_CACHE));
FIELD(FLAGS_TRACE_MODE, RTS_FLAGS, TraceFlags.tracing, int);
FIELD(FLAGS_TRACE_SCHEDULER, RTS_FLAGS, TraceFlags.scheduler, bool);
FIELD(FLAGS_TRACE_GC, RTS_FLAGS, TraceFlags.gc, bool);
FIELD(FLAGS_TRACE_NONMOVING, RTS_FLAGS, TraceFlags.nonmoving_gc, bool);
FIELD(FLAGS_TRACE_SPARK_SAMPLED, RTS_FLAGS, TraceFlags.sparks_sampled, bool);
FIELD(FLAGS_TRACE_SPARK_FULL, RTS_FLAGS, TraceFlags.sparks_full, bool);
FIELD(FLAGS_TRACE_USER, RTS_FLAGS, TraceFlags.user, bool);
FIELD(FLAGS_TRACE_IPE, RTS_FLAGS, TraceFlags.ipe, bool);
FIELD(FLAGS_DEBUG_SCHEDULER, RTS_FLAGS, DebugFlags.scheduler, bool);
FIELD(FLAGS_DEBUG_GC, RTS_FLAGS, DebugFlags.gc, bool);
FIELD(FLAGS_DEBUG_SPARKS, RTS_FLAGS, DebugFlags.sparks, bool);
FIELD(FLAGS_DEBUG_IPE, RTS_FLAGS, DebugFlags.ipe, bool);
OFFSET(MUTEX_BYTES, sizeof(pthread_mutex_t));
OFFSET(MUTEX_ALIGNMENT, _Alignof(pthread_mutex_t));
OFFSET(EVENTLOG_NOT_SUPPORTED_VALUE, EVENTLOG_NOT_SUPPORTED);
OFFSET(TRACE_NONE_VALUE, TRACE_NONE);
OFFSET(TRACE_IPE_VALUE, TRACE_IPE);
#if defined(TRACING)
OFFSET(TRACING_ENABLED, 1);
#else
OFFSET(TRACING_ENABLED, 0);
#endif
