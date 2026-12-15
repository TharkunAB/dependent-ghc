#include "ClosureLayout.h"
#include "rts/Hpc.h"

/* Measure the native coverage module and flag layouts. */
OFFSET(HPC_MODULE_BYTES, sizeof(HpcModuleInfo));
FIELD(HPC_MOD_NAME, HpcModuleInfo, modName, char *);
FIELD(HPC_TICK_COUNT, HpcModuleInfo, tickCount, StgWord32);
FIELD(HPC_HASH_NUMBER, HpcModuleInfo, hashNo, StgWord32);
FIELD(HPC_TIX_ARRAY, HpcModuleInfo, tixArr, StgWord64 *);
FIELD(HPC_FROM_FILE, HpcModuleInfo, from_file, bool);
FIELD(HPC_NEXT, HpcModuleInfo, next, HpcModuleInfo *);
FIELD(FLAGS_HPC_WRITE, RTS_FLAGS, HpcFlags.writeTixFile, bool);
FIELD(FLAGS_HPC_READ, RTS_FLAGS, HpcFlags.readTixFile, HPC_READ_FILE);
OFFSET(HPC_READ_IMPLICIT_VALUE, HPC_YES_IMPLICIT);
OFFSET(HPC_READ_EXPLICIT_VALUE, HPC_YES_EXPLICIT);
OFFSET(HPC_WORD64_BYTES, sizeof(StgWord64));
