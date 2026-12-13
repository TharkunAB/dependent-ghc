#include "ClosureLayout.h"
#include "Capability.h"
#include "Threads.h"
#include "rts/Bytecodes.h"
#include "sm/Storage.h"

/* Measure the threaded interpreter state and bytecode container. */
FIELD(REG_CURRENT_TSO, StgRegTable, rCurrentTSO, StgTSO *);
FIELD(REG_HP_LIM, StgRegTable, rHpLim, StgPtr);
FIELD(REG_CURRENT_NURSERY, StgRegTable, rCurrentNursery, bdescr *);
FIELD(REG_RET, StgRegTable, rRet, StgWord);
FIELD(TSO_STACKOBJ, StgTSO, stackobj, StgStack *);
FIELD(TSO_WHAT_NEXT, StgTSO, what_next, StgWord16);
FIELD(STACK_SP, StgStack, sp, StgPtr);
FIELD(STACK_SIZE, StgStack, stack_size, StgWord32);
OFFSET(STACK_DATA, offsetof(StgStack, stack));
FIELD(BCO_INSTRS, StgBCO, instrs, StgArrBytes *);
FIELD(BCO_LITERALS, StgBCO, literals, StgArrBytes *);
FIELD(ARR_BYTES, StgArrBytes, bytes, StgWord);
OFFSET(ARR_PAYLOAD, offsetof(StgArrBytes, payload));
OFFSET(UNDERFLOW_BYTES, sizeof(StgUnderflowFrame));
FIELD(BD_LINK, bdescr, link, bdescr *);
FIELD(GEN_NEW_LARGE_WORDS, generation, n_new_large_words, memcount);
OFFSET(CAP_REG_OFFSET, offsetof(Capability, r));
OFFSET(RESERVED_STACK_WORDS_VALUE, RESERVED_STACK_WORDS);
OFFSET(INTERP_STACK_CHECK_WORDS, INTERP_STACK_CHECK_THRESH);
OFFSET(THREAD_INTERPRET_VALUE, ThreadInterpret);
OFFSET(THREAD_RUN_GHC_VALUE, ThreadRunGHC);
OFFSET(HEAP_OVERFLOW_VALUE, HeapOverflow);
OFFSET(STACK_OVERFLOW_VALUE, StackOverflow);
OFFSET(THREAD_YIELDING_VALUE, ThreadYielding);
OFFSET(BCI_FLAG_LARGE_ARGS, bci_FLAG_LARGE_ARGS);
OFFSET(BCI_STKCHECK, bci_STKCHECK);
OFFSET(BCI_PUSH_L, bci_PUSH_L);
OFFSET(BCI_PUSH_LL, bci_PUSH_LL);
OFFSET(BCI_PUSH_LLL, bci_PUSH_LLL);
OFFSET(BCI_PUSH_UBX, bci_PUSH_UBX);
OFFSET(BCI_SLIDE, bci_SLIDE);
OFFSET(BCI_JMP, bci_JMP);
OFFSET(BCI_RETURN_P, bci_RETURN_P);
OFFSET(BCI_RETURN_N, bci_RETURN_N);
OFFSET(BCI_BCO_NAME, bci_BCO_NAME);
OFFSET(BCI_SWIZZLE, bci_SWIZZLE);
OFFSET(BCI_CASEFAIL, bci_CASEFAIL);
