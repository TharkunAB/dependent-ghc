#include "ClosureLayout.h"

/* Measure the AP_STACK payload and closure tag for the selected RTS way. */
OFFSET(AP_STACK_PAYLOAD, offsetof(StgAP_STACK, payload));
OFFSET(CLOSURE_TAG_MASK, TAG_MASK);
