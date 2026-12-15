#include "ClosureLayout.h"
#include "rts/storage/InfoTables.h"

/* Check the native constructor table and static closure layout. */
OFFSET(CONSTR_NOCAF_TYPE, CONSTR_NOCAF);
OFFSET(INFO_TABLE_BYTES, sizeof(StgInfoTable));
OFFSET(CON_INFO_TABLE_BYTES, sizeof(StgConInfoTable));
OFFSET(CLOSURE_BYTES, sizeof(StgClosure));
