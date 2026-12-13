#include "ClosureLayout.h"
#include "IOManager.h"

#if !defined(IOMGR_DEFAULT_THREADED_MIO) || !defined(IOMGR_DEFAULT_NON_THREADED_POLL)
#error The native Rust RTS supports only MIO and poll defaults.
#endif

GHC_STATIC_ASSERT(IOMgrNotInitialised == (1u << 31),
                  "Rust uses the native uninitialized I/O manager bit");

/* Measure the configured I/O manager values for each RTS way. */
FIELD(MISC_IO_MANAGER, RTS_FLAGS, MiscFlags.ioManager, IO_MANAGER_FLAG);
OFFSET(IO_FLAG_AUTO, IO_MNGR_FLAG_AUTO);
#if defined(THREADED_RTS)
OFFSET(IO_MANAGER_DEFAULT_VALUE, IO_MANAGER_MIO_POSIX);
#else
OFFSET(IO_MANAGER_DEFAULT_VALUE, IO_MANAGER_POLL);
#endif
OFFSET(IO_FEATURE_IN_RTS, IOMgrInRTS);
