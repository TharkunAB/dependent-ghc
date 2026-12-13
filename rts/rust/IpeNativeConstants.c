#include "ClosureLayout.h"
#include "rts/IPE.h"

/* Measure the on-disk IPE representation for the selected native way. */
OFFSET(IPE_ENTRY_BYTES, sizeof(IpeBufferEntry));
FIELD(IPE_ENTRY_TABLE_NAME, IpeBufferEntry, table_name, uint32_t);
FIELD(IPE_ENTRY_CLOSURE_DESC, IpeBufferEntry, closure_desc, uint32_t);
FIELD(IPE_ENTRY_TY_DESC, IpeBufferEntry, ty_desc, uint32_t);
FIELD(IPE_ENTRY_LABEL, IpeBufferEntry, label, uint32_t);
FIELD(IPE_ENTRY_SRC_FILE, IpeBufferEntry, src_file, uint32_t);
FIELD(IPE_ENTRY_SRC_SPAN, IpeBufferEntry, src_span, uint32_t);
OFFSET(IPE_ENTRIES_DATA, offsetof(IpeBufferEntryBlock, entries));
OFFSET(IPE_STRINGS_DATA, offsetof(IpeStringTableBlock, string_table));
FIELD(IPE_NODE_NEXT, IpeBufferListNode, next, IpeBufferListNode *);
FIELD(IPE_NODE_ID, IpeBufferListNode, node_id, uint32_t);
FIELD(IPE_NODE_COMPRESSED, IpeBufferListNode, compressed, StgWord);
FIELD(IPE_NODE_COUNT, IpeBufferListNode, count, StgWord);
FIELD(IPE_NODE_TABLES, IpeBufferListNode, tables, const StgInfoTable **);
FIELD(IPE_NODE_ENTRIES, IpeBufferListNode, entries_block, IpeBufferEntryBlock *);
FIELD(IPE_NODE_ENTRIES_SIZE, IpeBufferListNode, entries_size, StgWord);
FIELD(IPE_NODE_STRINGS, IpeBufferListNode, string_table_block, const IpeStringTableBlock *);
FIELD(IPE_NODE_STRINGS_SIZE, IpeBufferListNode, string_table_size, StgWord);
FIELD(IPE_NODE_UNIT, IpeBufferListNode, unit_id, uint32_t);
FIELD(IPE_NODE_MODULE, IpeBufferListNode, module_name, uint32_t);
OFFSET(IPE_NODE_BYTES, sizeof(IpeBufferListNode));
OFFSET(IPE_PROV_BYTES, sizeof(InfoProv));
OFFSET(IPE_PROV_ENT_BYTES, sizeof(InfoProvEnt));
OFFSET(IPE_DESC_BUFFER_BYTES, CLOSURE_DESC_BUFFER_SIZE);
GHC_STATIC_ASSERT(IPE_MAGIC_WORD == 0x4950450049504500UL, "native IPE magic must match Rust");
#if HAVE_LIBZSTD == 1
OFFSET(IPE_ZSTD_AVAILABLE, 1);
#else
OFFSET(IPE_ZSTD_AVAILABLE, 0);
#endif
