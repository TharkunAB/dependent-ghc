#include "ClosureLayout.h"
#include "Capability.h"
#include "STM.h"

/* Measure STM lifecycle fields for the selected RTS way. */
FIELD(CAP_FREE_TREC_HEADERS, Capability, free_trec_headers, StgTRecHeader *);
FIELD(CAP_FREE_TREC_CHUNKS, Capability, free_trec_chunks, StgTRecChunk *);
FIELD(CAP_FREE_WATCH_QUEUES, Capability, free_tvar_watch_queues, StgTVarWatchQueue *);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(TREC_CURRENT_CHUNK, StgTRecHeader, current_chunk, StgTRecChunk *);
FIELD(TREC_STATE, StgTRecHeader, state, TRecState);
FIELD(CHUNK_PREV, StgTRecChunk, prev_chunk, StgTRecChunk *);
FIELD(CHUNK_NEXT_INDEX, StgTRecChunk, next_entry_idx, StgWord);
FIELD(CHUNK_ENTRIES, StgTRecChunk, entries[0], TRecEntry);
FIELD(ENTRY_TVAR, TRecEntry, tvar, StgTVar *);
FIELD(ENTRY_EXPECTED, TRecEntry, expected_value, StgClosure *);
FIELD(ENTRY_NEW, TRecEntry, new_value, StgClosure *);
FIELD(TVAR_CURRENT, StgTVar, current_value, StgClosure *);
FIELD(TVAR_FIRST_WATCH, StgTVar, first_watch_queue_entry, StgTVarWatchQueue *);
FIELD(WATCH_NEXT, StgTVarWatchQueue, next_queue_entry, StgTVarWatchQueue *);
FIELD(WATCH_PREV, StgTVarWatchQueue, prev_queue_entry, StgTVarWatchQueue *);
OFFSET(ENTRY_SIZE, sizeof(TRecEntry));
OFFSET(FULL_CHUNK_ENTRIES, TREC_CHUNK_NUM_ENTRIES);
OFFSET(TREC_CONDEMNED_VALUE, TREC_CONDEMNED);
OFFSET(TREC_WAITING_VALUE, TREC_WAITING);
