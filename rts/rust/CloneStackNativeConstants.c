#include "ClosureLayout.h"
#include "Capability.h"
#include "CloneStack.h"
#include "rts/RtsToHsIface.h"

/* Measure clone, message, and STG return-frame fields by RTS way. */
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
FIELD(STACK_DIRTY, StgStack, dirty, StgWord8);
FIELD(STACK_SP, StgStack, sp, StgPtr);
OFFSET(STACK_DATA, offsetof(StgStack, stack));
OFFSET(UNDERFLOW_BYTES, sizeof(StgUnderflowFrame));
FIELD(UNDERFLOW_INFO, StgUnderflowFrame, info, const StgInfoTable *);
FIELD(UNDERFLOW_NEXT, StgUnderflowFrame, next_chunk, StgStack *);
FIELD(TSO_CAP, StgTSO, cap, Capability *);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_TOTAL_STACK_SIZE, StgTSO, tot_stack_size, StgWord32);
FIELD(TSO_ALLOC_LIMIT, StgTSO, alloc_limit, StgInt64);
FIELD(MSG_INFO, MessageCloneStack, header.info, const StgInfoTable *);
FIELD(MSG_LINK, MessageCloneStack, link, Message *);
FIELD(MSG_RESULT, MessageCloneStack, result, StgMVar *);
FIELD(MSG_TSO, MessageCloneStack, tso, StgTSO *);
OFFSET(MSG_WORDS, sizeofW(MessageCloneStack));
FIELD(IFACE_STACK_SNAPSHOT, HsIface, StackSnapshot_closure, StgClosure *);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
FIELD(CAP_TOTAL_ALLOCATED, Capability, total_allocated, uint64_t);
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_HP_ALLOC, StgRegTable, rHpAlloc, StgWord);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(BD_START, bdescr, start, StgPtr);
FIELD(BD_FREE, bdescr, free, StgPtr);
FIELD(BD_BLOCKS, bdescr, blocks, StgWord32);
FIELD(REG_R1, StgRegTable, rR1, StgUnion);
FIELD(REG_R2, StgRegTable, rR2, StgUnion);
FIELD(REG_R3, StgRegTable, rR3, StgUnion);
FIELD(REG_R4, StgRegTable, rR4, StgUnion);
FIELD(REG_R5, StgRegTable, rR5, StgUnion);
FIELD(REG_R6, StgRegTable, rR6, StgUnion);
FIELD(REG_D1, StgRegTable, rD1, StgDouble);
FIELD(REG_D2, StgRegTable, rD2, StgDouble);
FIELD(REG_D3, StgRegTable, rD3, StgDouble);
FIELD(REG_D4, StgRegTable, rD4, StgDouble);
FIELD(REG_D5, StgRegTable, rD5, StgDouble);
FIELD(REG_D6, StgRegTable, rD6, StgDouble);
FIELD(REG_XMM1, StgRegTable, rXMM1, StgWord128);
FIELD(REG_XMM2, StgRegTable, rXMM2, StgWord128);
FIELD(REG_XMM3, StgRegTable, rXMM3, StgWord128);
FIELD(REG_XMM4, StgRegTable, rXMM4, StgWord128);
FIELD(REG_XMM5, StgRegTable, rXMM5, StgWord128);
FIELD(REG_XMM6, StgRegTable, rXMM6, StgWord128);
FIELD(REG_YMM1, StgRegTable, rYMM1, StgWord256);
FIELD(REG_YMM2, StgRegTable, rYMM2, StgWord256);
FIELD(REG_YMM3, StgRegTable, rYMM3, StgWord256);
FIELD(REG_YMM4, StgRegTable, rYMM4, StgWord256);
FIELD(REG_YMM5, StgRegTable, rYMM5, StgWord256);
FIELD(REG_YMM6, StgRegTable, rYMM6, StgWord256);
FIELD(REG_ZMM1, StgRegTable, rZMM1, StgWord512);
FIELD(REG_ZMM2, StgRegTable, rZMM2, StgWord512);
FIELD(REG_ZMM3, StgRegTable, rZMM3, StgWord512);
FIELD(REG_ZMM4, StgRegTable, rZMM4, StgWord512);
FIELD(REG_ZMM5, StgRegTable, rZMM5, StgWord512);
FIELD(REG_ZMM6, StgRegTable, rZMM6, StgWord512);
OFFSET(BLOCK_BYTES, BLOCK_SIZE);
OFFSET(RESERVED_STACK_WORDS_VALUE, RESERVED_STACK_WORDS);
OFFSET(UNDERFLOW_FRAME_TYPE, UNDERFLOW_FRAME);
#if defined(DEBUG)
OFFSET(DEBUG_ENABLED, 1);
#else
OFFSET(DEBUG_ENABLED, 0);
#endif
