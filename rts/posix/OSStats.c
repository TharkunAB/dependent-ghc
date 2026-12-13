/* -----------------------------------------------------------------------------
 *
 * (c) The GHC Team 2005
 *
 * Machine-dependent process statistics functions
 *
 * ---------------------------------------------------------------------------*/

// Not POSIX, due to use of ru_majflt in getPageFaults()
// #include "rts/PosixSource.h"

#include "Rts.h"
#include "OSStats.h"

#include <unistd.h>

#if defined(HAVE_SYS_RESOURCE_H)
# include <sys/resource.h>
#endif

#if defined(USE_RUST_RTS) && !defined(TSAN_ENABLED) && \
    defined(linux_HOST_OS) && defined(x86_64_HOST_ARCH) && \
    defined(HAVE_GETRUSAGE)
#define GHC_RUST_POSIX_STATS 1
GHC_STATIC_ASSERT(sizeof(struct rusage) == 144 &&
                  offsetof(struct rusage, ru_majflt) == 72,
                  "Rust resource usage layout");
RTS_PRIVATE long ghc_rust_page_faults(int who);
#endif

long getPageFaults(void)
{
#if !defined(HAVE_GETRUSAGE) || defined(haiku_HOST_OS)
    return 0;
#elif defined(GHC_RUST_POSIX_STATS)
    return ghc_rust_page_faults(RUSAGE_SELF);
#else
    struct rusage t;
    getrusage(RUSAGE_SELF, &t);
    return(t.ru_majflt);
#endif
}
