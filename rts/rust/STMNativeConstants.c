#include "ClosureLayout.h"
#include "Capability.h"
#include "STM.h"

/* Measure STM fields for the selected RTS way. */
FIELD(CAP_FREE_TREC_HEADERS, Capability, free_trec_headers, StgTRecHeader *);
FIELD(CAP_FREE_TREC_CHUNKS, Capability, free_trec_chunks, StgTRecChunk *);
FIELD(CAP_FREE_WATCH_QUEUES, Capability, free_tvar_watch_queues, StgTVarWatchQueue *);
FIELD(CAP_TRANSACTION_TOKENS, Capability, transaction_tokens, uint32_t);
FIELD(TREC_OUTER, StgTRecHeader, enclosing_trec, StgTRecHeader *);
FIELD(TREC_CURRENT_CHUNK, StgTRecHeader, current_chunk, StgTRecChunk *);
FIELD(TREC_STATE, StgTRecHeader, state, TRecState);
FIELD(CHUNK_PREV, StgTRecChunk, prev_chunk, StgTRecChunk *);
FIELD(CHUNK_NEXT_INDEX, StgTRecChunk, next_entry_idx, StgWord);
FIELD(CHUNK_ENTRIES, StgTRecChunk, entries[0], TRecEntry);
FIELD(ENTRY_TVAR, TRecEntry, tvar, StgTVar *);
FIELD(ENTRY_EXPECTED, TRecEntry, expected_value, StgClosure *);
FIELD(ENTRY_NEW, TRecEntry, new_value, StgClosure *);
#if defined(THREADED_RTS)
FIELD(ENTRY_NUM_UPDATES, TRecEntry, num_updates, StgInt);
#else
OFFSET(ENTRY_NUM_UPDATES, 0);
#endif
FIELD(TVAR_CURRENT, StgTVar, current_value, StgClosure *);
FIELD(TVAR_FIRST_WATCH, StgTVar, first_watch_queue_entry, StgTVarWatchQueue *);
FIELD(TVAR_NUM_UPDATES, StgTVar, num_updates, StgInt);
FIELD(WATCH_CLOSURE, StgTVarWatchQueue, closure, StgClosure *);
FIELD(WATCH_NEXT, StgTVarWatchQueue, next_queue_entry, StgTVarWatchQueue *);
FIELD(WATCH_PREV, StgTVarWatchQueue, prev_queue_entry, StgTVarWatchQueue *);
FIELD(TSO_TREC, StgTSO, trec, StgTRecHeader *);
FIELD(TSO_WHY_BLOCKED, StgTSO, why_blocked, StgWord32);
FIELD(TSO_BLOCK_INFO_UNUSED, StgTSO, block_info.unused, StgTSO *);
OFFSET(TREC_HEADER_WORDS, sizeofW(StgTRecHeader));
OFFSET(TREC_CHUNK_WORDS, sizeofW(StgTRecChunk));
OFFSET(WATCH_QUEUE_WORDS, sizeofW(StgTVarWatchQueue));
OFFSET(ENTRY_SIZE, sizeof(TRecEntry));
OFFSET(FULL_CHUNK_ENTRIES, TREC_CHUNK_NUM_ENTRIES);
OFFSET(TREC_ACTIVE_VALUE, TREC_ACTIVE);
OFFSET(TREC_CONDEMNED_VALUE, TREC_CONDEMNED);
OFFSET(TREC_ABORTED_VALUE, TREC_ABORTED);
OFFSET(TREC_WAITING_VALUE, TREC_WAITING);
OFFSET(BLOCKED_ON_STM_VALUE, BlockedOnSTM);
