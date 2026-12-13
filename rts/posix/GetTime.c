/* -----------------------------------------------------------------------------
 *
 * (c) The GHC Team 2005
 *
 * Machine-dependent time measurement functions
 *
 * ---------------------------------------------------------------------------*/

#include "rts/PosixSource.h"
#if defined(darwin_HOST_OS) || defined(ios_HOST_OS)
#define _DARWIN_C_SOURCE 1
#endif
#include "Rts.h"
#include "GetTime.h"
#include "Clock.h"

#include <unistd.h>
#include <time.h>

#if defined(solaris2_HOST_OS)
#include <sys/time.h>
#endif

#if defined(HAVE_SYS_RESOURCE_H)
# include <sys/resource.h>
#endif

#if !defined(HAVE_CLOCK_GETTIME)
#error We reqire clock_gettime. This should have been checked in configure.ac
#elif !defined(_POSIX_MONOTONIC_CLOCK)
#warning _POSIX_MONOTONIC_CLOCK not defined, which is likely to be a problem.
#endif

#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && !defined(PROFILING) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH)
#define GHC_RUST_POSIX_CLOCK 1
GHC_STATIC_ASSERT(TIME_RESOLUTION == 1000000000 && EXIT_FAILURE == 1,
                  "Rust clock units and exit code");
GHC_STATIC_ASSERT(sizeof(clockid_t) == sizeof(int) &&
                  sizeof(struct timespec) == 16 &&
                  offsetof(struct timespec, tv_sec) == 0 &&
                  offsetof(struct timespec, tv_nsec) == 8,
                  "Rust timespec layout");
RTS_PRIVATE StgWord64 ghc_rust_monotonic_ns(clockid_t clock);
#endif

static Time getClockTime(clockid_t clock)
{
#if defined(GHC_RUST_POSIX_CLOCK)
    return (Time)ghc_rust_monotonic_ns(clock);
#elif defined(HAVE_CLOCK_GETTIME_NSEC_NP)
    /* Non-standard extension on macOS, allowing fewer conversions. */
    uint64_t nsec = clock_gettime_nsec_np(clock);
    if (RTS_LIKELY(nsec)) {
        return (Time)nsec;
    } else {
        sysErrorBelch("clock_gettime_nsec_np");
        stg_exit(EXIT_FAILURE);
    }
#else
    struct timespec ts;
    int res = clock_gettime(clock, &ts);
    if (RTS_LIKELY(res == 0)) {
        return SecondsToTime(ts.tv_sec) + NSToTime(ts.tv_nsec);
    } else {
        sysErrorBelch("clock_gettime");
        stg_exit(EXIT_FAILURE);
    }
#endif
}

Time getCurrentThreadCPUTime(void)
{
#if defined(solaris2_HOST_OS)
    // On OpenSolaris derivatives, the constant CLOCK_THREAD_CPUTIME_ID is
    // defined in a system header but it isn't actually usable. clock_gettime(2)
    // always returns EINVAL. Use solaris-specific gethrvtime(3) as an
    // alternative.
    return NSToTime(gethrvtime());
#else
    return getClockTime(RTS_CLOCK_CPUTIME_THREAD);
#endif
}

Time getProcessCPUTime(void)
{
    return getClockTime(RTS_CLOCK_CPUTIME_PROCESS);
}

Time getMonotonicTime(void)
{
    return getClockTime(RTS_CLOCK_MONOTONIC);
}

Time getHighResolutionTime(void)
{
    return getClockTime(RTS_CLOCK_HIGHRES);
}

Time getWallClockTime(void)
{
    return getClockTime(RTS_CLOCK_REALTIME);
}
