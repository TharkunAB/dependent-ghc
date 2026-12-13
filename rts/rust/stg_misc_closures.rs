// Native info tables for the non-enterable closures used by the Rust RTS.
// Keep the table immediately before its entry code. The collector reads the
// table through the entry address.

macro_rules! non_enterable_info {
    ($name:literal, $ptrs:literal, $nonptrs:literal, $tag:literal,
     $message:literal, $prof_type:literal, $prof_desc:literal) => {
        #[cfg(not(ghc_rts_profiling))]
        core::arch::global_asm!(
            concat!(
                ".section .rodata\n.L",
                $name,
                "_message:\n.asciz \"",
                $message,
                "\"\n",
                ".text\n.balign 8\n",
                ".quad (",
                stringify!($nonptrs),
                " << 32) | ",
                stringify!($ptrs),
                "\n",
                ".long ",
                stringify!($tag),
                "\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq .L",
                $name,
                "_message(%rip), %rdi\n",
                "movq %rbx, %rsi\nsubq $8, %rsp\nxorl %eax, %eax\n",
                "call pbarf@PLT\nud2\n",
                ".size ",
                $name,
                "_info, .-",
                $name,
                "_info\n",
            ),
            options(att_syntax)
        );

        #[cfg(ghc_rts_profiling)]
        core::arch::global_asm!(
            concat!(
                ".section .rodata\n",
                ".L",
                $name,
                "_message:\n.asciz \"",
                $message,
                "\"\n",
                ".L",
                $name,
                "_prof_type:\n.asciz \"",
                $prof_type,
                "\"\n",
                ".L",
                $name,
                "_prof_desc:\n.asciz \"",
                $prof_desc,
                "\"\n",
                ".text\n.balign 8\n",
                ".long .L",
                $name,
                "_prof_type - ",
                $name,
                "_info\n.long 0\n",
                ".long .L",
                $name,
                "_prof_desc - ",
                $name,
                "_info\n.long 0\n",
                ".quad (",
                stringify!($nonptrs),
                " << 32) | ",
                stringify!($ptrs),
                "\n",
                ".long ",
                stringify!($tag),
                "\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq .L",
                $name,
                "_message(%rip), %rdi\n",
                "movq %rbx, %rsi\nsubq $8, %rsp\nxorl %eax, %eax\n",
                "call pbarf@PLT\nud2\n",
                ".size ",
                $name,
                "_info, .-",
                $name,
                "_info\n",
            ),
            options(att_syntax)
        );
    };
}

non_enterable_info!(
    "stg_BLOCKING_QUEUE_CLEAN",
    4,
    0,
    37,
    "BLOCKING_QUEUE_CLEAN object (%p) entered!",
    "BLOCKING_QUEUE",
    "BLOCKING_QUEUE"
);
non_enterable_info!(
    "stg_BLOCKING_QUEUE_DIRTY",
    4,
    0,
    37,
    "BLOCKING_QUEUE_DIRTY object (%p) entered!",
    "BLOCKING_QUEUE",
    "BLOCKING_QUEUE"
);
non_enterable_info!(
    "stg_WEAK",
    1,
    4,
    49,
    "WEAK object (%p) entered!",
    "WEAK",
    "WEAK"
);
non_enterable_info!(
    "stg_DEAD_WEAK",
    0,
    5,
    1,
    "DEAD_WEAK object (%p) entered!",
    "DEAD_WEAK",
    "DEAD_WEAK"
);
non_enterable_info!(
    "stg_NO_FINALIZER",
    0,
    1,
    7,
    "NO_FINALIZER object (%p) entered!",
    "NO_FINALIZER",
    "NO_FINALIZER"
);
non_enterable_info!(
    "stg_MVAR_CLEAN",
    3,
    0,
    39,
    "MVAR object (%p) entered!",
    "MVAR",
    "MVAR"
);
non_enterable_info!(
    "stg_MVAR_DIRTY",
    3,
    0,
    40,
    "MVAR object (%p) entered!",
    "MVAR",
    "MVAR"
);
non_enterable_info!(
    "stg_MVAR_TSO_QUEUE",
    2,
    0,
    50,
    "MVAR_TSO_QUEUE object (%p) entered!",
    "MVAR_TSO_QUEUE",
    "MVAR_TSO_QUEUE"
);
non_enterable_info!(
    "stg_STACK",
    0,
    0,
    53,
    "STACK object (%p) entered!",
    "STACK",
    "STACK"
);
non_enterable_info!(
    "stg_TVAR_CLEAN",
    2,
    1,
    41,
    "TVAR_CLEAN object (%p) entered!",
    "TVAR",
    "TVAR"
);
non_enterable_info!(
    "stg_TVAR_DIRTY",
    2,
    1,
    41,
    "TVAR_DIRTY object (%p) entered!",
    "TVAR",
    "TVAR"
);
non_enterable_info!(
    "stg_TVAR_WATCH_QUEUE",
    3,
    0,
    51,
    "TVAR_WATCH_QUEUE object (%p) entered!",
    "TVAR_WATCH_QUEUE",
    "TVAR_WATCH_QUEUE"
);
non_enterable_info!(
    "stg_TREC_CHUNK",
    0,
    0,
    54,
    "TREC_CHUNK object (%p) entered!",
    "TREC_CHUNK",
    "TREC_CHUNK"
);
non_enterable_info!(
    "stg_TREC_HEADER",
    2,
    1,
    51,
    "TREC_HEADER object (%p) entered!",
    "TREC_HEADER",
    "TREC_HEADER"
);
non_enterable_info!(
    "stg_STABLE_NAME",
    0,
    1,
    50,
    "STABLE_NAME object (%p) entered!",
    "STABLE_NAME",
    "STABLE_NAME"
);
non_enterable_info!(
    "stg_ARR_WORDS",
    0,
    0,
    42,
    "ARR_WORDS object (%p) entered!",
    "ARR_WORDS",
    "ARR_WORDS"
);
non_enterable_info!(
    "stg_MUT_ARR_PTRS_CLEAN",
    0,
    0,
    43,
    "MUT_ARR_PTRS_CLEAN object (%p) entered!",
    "MUT_ARR_PTRS_CLEAN",
    "MUT_ARR_PTRS_CLEAN"
);
non_enterable_info!(
    "stg_MUT_ARR_PTRS_DIRTY",
    0,
    0,
    44,
    "MUT_ARR_PTRS_DIRTY object (%p) entered!",
    "MUT_ARR_PTRS_DIRTY",
    "MUT_ARR_PTRS_DIRTY"
);
non_enterable_info!(
    "stg_MUT_ARR_PTRS_FROZEN_CLEAN",
    0,
    0,
    46,
    "MUT_ARR_PTRS_FROZEN_CLEAN object (%p) entered!",
    "MUT_ARR_PTRS_FROZEN_CLEAN",
    "MUT_ARR_PTRS_FROZEN_CLEAN"
);
non_enterable_info!(
    "stg_SMALL_MUT_ARR_PTRS_CLEAN",
    0,
    0,
    59,
    "SMALL_MUT_ARR_PTRS_CLEAN object (%p) entered!",
    "SMALL_MUT_ARR_PTRS_CLEAN",
    "SMALL_MUT_ARR_PTRS_CLEAN"
);
non_enterable_info!(
    "stg_SMALL_MUT_ARR_PTRS_DIRTY",
    0,
    0,
    60,
    "SMALL_MUT_ARR_PTRS_DIRTY object (%p) entered!",
    "SMALL_MUT_ARR_PTRS_DIRTY",
    "SMALL_MUT_ARR_PTRS_DIRTY"
);
non_enterable_info!(
    "stg_COMPACT_NFDATA_CLEAN",
    0,
    9,
    63,
    "COMPACT_NFDATA_CLEAN object (%p) entered!",
    "COMPACT_NFDATA",
    "COMPACT_NFDATA"
);
non_enterable_info!(
    "stg_COMPACT_NFDATA_DIRTY",
    0,
    9,
    63,
    "COMPACT_NFDATA_DIRTY object (%p) entered!",
    "COMPACT_NFDATA",
    "COMPACT_NFDATA"
);
non_enterable_info!(
    "stg_MUT_VAR_CLEAN",
    1,
    0,
    47,
    "MUT_VAR_CLEAN object (%p) entered!",
    "MUT_VAR_CLEAN",
    "MUT_VAR_CLEAN"
);
non_enterable_info!(
    "stg_MUT_VAR_DIRTY",
    1,
    0,
    48,
    "MUT_VAR_DIRTY object (%p) entered!",
    "MUT_VAR_DIRTY",
    "MUT_VAR_DIRTY"
);
non_enterable_info!(
    "stg_CLOSURE_TABLE_NULL",
    0,
    1,
    7,
    "CLOSURE_TABLE_NULL object (%p) entered!",
    "CLOSURE_TABLE_NULL",
    "CLOSURE_TABLE_NULL"
);
non_enterable_info!(
    "stg_TIMEOUT_QUEUE_EMPTY",
    0,
    1,
    7,
    "TIMEOUT_QUEUE_EMPTY object (%p) entered!",
    "TIMEOUT_QUEUE_EMPTY",
    "TIMEOUT_QUEUE_EMPTY"
);
non_enterable_info!(
    "stg_END_STM_WATCH_QUEUE",
    0,
    1,
    7,
    "END_STM_WATCH_QUEUE object (%p) entered!",
    "END_STM_WATCH_QUEUE",
    "END_STM_WATCH_QUEUE"
);
non_enterable_info!(
    "stg_END_STM_CHUNK_LIST",
    0,
    1,
    7,
    "END_STM_CHUNK_LIST object (%p) entered!",
    "END_STM_CHUNK_LIST",
    "END_STM_CHUNK_LIST"
);
non_enterable_info!(
    "stg_NO_TREC",
    0,
    1,
    7,
    "NO_TREC object (%p) entered!",
    "NO_TREC",
    "NO_TREC"
);

non_enterable_info!(
    "stg_SRT_1",
    1,
    0,
    2,
    "SRT_1 object (%p) entered!",
    "SRT_1",
    "SRT_1"
);
non_enterable_info!(
    "stg_SRT_2",
    2,
    0,
    4,
    "SRT_2 object (%p) entered!",
    "SRT_2",
    "SRT_2"
);
non_enterable_info!(
    "stg_SRT_3",
    3,
    0,
    1,
    "SRT_3 object (%p) entered!",
    "SRT_3",
    "SRT_3"
);
non_enterable_info!(
    "stg_SRT_4",
    4,
    0,
    1,
    "SRT_4 object (%p) entered!",
    "SRT_4",
    "SRT_4"
);
non_enterable_info!(
    "stg_SRT_5",
    5,
    0,
    1,
    "SRT_5 object (%p) entered!",
    "SRT_5",
    "SRT_5"
);
non_enterable_info!(
    "stg_SRT_6",
    6,
    0,
    1,
    "SRT_6 object (%p) entered!",
    "SRT_6",
    "SRT_6"
);
non_enterable_info!(
    "stg_SRT_7",
    7,
    0,
    1,
    "SRT_7 object (%p) entered!",
    "SRT_7",
    "SRT_7"
);
non_enterable_info!(
    "stg_SRT_8",
    8,
    0,
    1,
    "SRT_8 object (%p) entered!",
    "SRT_8",
    "SRT_8"
);
non_enterable_info!(
    "stg_SRT_9",
    9,
    0,
    1,
    "SRT_9 object (%p) entered!",
    "SRT_9",
    "SRT_9"
);
non_enterable_info!(
    "stg_SRT_10",
    10,
    0,
    1,
    "SRT_10 object (%p) entered!",
    "SRT_10",
    "SRT_10"
);
non_enterable_info!(
    "stg_SRT_11",
    11,
    0,
    1,
    "SRT_11 object (%p) entered!",
    "SRT_11",
    "SRT_11"
);
non_enterable_info!(
    "stg_SRT_12",
    12,
    0,
    1,
    "SRT_12 object (%p) entered!",
    "SRT_12",
    "SRT_12"
);
non_enterable_info!(
    "stg_SRT_13",
    13,
    0,
    1,
    "SRT_13 object (%p) entered!",
    "SRT_13",
    "SRT_13"
);
non_enterable_info!(
    "stg_SRT_14",
    14,
    0,
    1,
    "SRT_14 object (%p) entered!",
    "SRT_14",
    "SRT_14"
);
non_enterable_info!(
    "stg_SRT_15",
    15,
    0,
    1,
    "SRT_15 object (%p) entered!",
    "SRT_15",
    "SRT_15"
);
non_enterable_info!(
    "stg_SRT_16",
    16,
    0,
    1,
    "SRT_16 object (%p) entered!",
    "SRT_16",
    "SRT_16"
);
non_enterable_info!(
    "stg_MUT_ARR_PTRS_FROZEN_DIRTY",
    0,
    0,
    45,
    "MUT_ARR_PTRS_FROZEN_DIRTY object (%p) entered!",
    "MUT_ARR_PTRS_FROZEN_DIRTY",
    "MUT_ARR_PTRS_FROZEN_DIRTY"
);
non_enterable_info!(
    "stg_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY",
    0,
    0,
    61,
    "SMALL_MUT_ARR_PTRS_FROZEN_DIRTY object (%p) entered!",
    "SMALL_MUT_ARR_PTRS_FROZEN_DIRTY",
    "SMALL_MUT_ARR_PTRS_FROZEN_DIRTY"
);

// A static indirection enters the untagged indirectee in R1.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 1
    .long 28
    .long 0
    .globl stg_IND_STATIC_info
    .type stg_IND_STATIC_info, @object
stg_IND_STATIC_info:
    movq 8(%rbx), %rbx
    andq $-8, %rbx
    movq (%rbx), %rax
    jmp *%rax
    .size stg_IND_STATIC_info, .-stg_IND_STATIC_info
"#,
    options(att_syntax)
);

#[cfg(ghc_rts_profiling)]
core::arch::global_asm!(
    r#"
    .section .rodata
.Lstg_IND_STATIC_type:
    .asciz "IND_STATIC"
    .text
    .balign 8
    .long .Lstg_IND_STATIC_type - stg_IND_STATIC_info
    .long 0
    .long .Lstg_IND_STATIC_type - stg_IND_STATIC_info
    .long 0
    .quad 1
    .long 28
    .long 0
    .globl stg_IND_STATIC_info
    .type stg_IND_STATIC_info, @object
stg_IND_STATIC_info:
    movq 24(%rbx), %rbx
    andq $-8, %rbx
    movq (%rbx), %rax
    jmp *%rax
    .size stg_IND_STATIC_info, .-stg_IND_STATIC_info
"#,
    options(att_syntax)
);

// The interpreter returns constructor tags through R1.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_interp_constr1_entry
stg_interp_constr1_entry:
    addq $1, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr2_entry
stg_interp_constr2_entry:
    addq $2, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr3_entry
stg_interp_constr3_entry:
    addq $3, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr4_entry
stg_interp_constr4_entry:
    addq $4, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr5_entry
stg_interp_constr5_entry:
    addq $5, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr6_entry
stg_interp_constr6_entry:
    addq $6, %rbx
    jmp *(%rbp)
    .globl stg_interp_constr7_entry
stg_interp_constr7_entry:
    addq $7, %rbx
    jmp *(%rbp)
"#,
    options(att_syntax)
);

// The dead-thread frame carries a one-word bitmap. Entering it is an error.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .section .rodata
.Lstg_dead_thread_message:
    .asciz "stg_dead_thread entered!"
    .text
    .balign 8
    .quad 1
    .long 30
    .long 0
    .globl stg_dead_thread_info
    .type stg_dead_thread_info, @object
stg_dead_thread_info:
    leaq .Lstg_dead_thread_message(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2
    .size stg_dead_thread_info, .-stg_dead_thread_info
"#,
    options(att_syntax)
);

#[cfg(ghc_rts_profiling)]
core::arch::global_asm!(
    r#"
    .data
    .balign 8
    .globl stg_NO_FINALIZER_closure
    .type stg_NO_FINALIZER_closure, @object
stg_NO_FINALIZER_closure:
    .quad stg_NO_FINALIZER_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_NO_FINALIZER_closure, .-stg_NO_FINALIZER_closure

    .balign 8
    .globl stg_CLOSURE_TABLE_NULL_closure
    .type stg_CLOSURE_TABLE_NULL_closure, @object
stg_CLOSURE_TABLE_NULL_closure:
    .quad stg_CLOSURE_TABLE_NULL_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_CLOSURE_TABLE_NULL_closure, .-stg_CLOSURE_TABLE_NULL_closure

    .balign 8
    .globl stg_TIMEOUT_QUEUE_EMPTY_closure
    .type stg_TIMEOUT_QUEUE_EMPTY_closure, @object
stg_TIMEOUT_QUEUE_EMPTY_closure:
    .quad stg_TIMEOUT_QUEUE_EMPTY_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_TIMEOUT_QUEUE_EMPTY_closure, .-stg_TIMEOUT_QUEUE_EMPTY_closure

    .balign 8
    .globl stg_END_STM_WATCH_QUEUE_closure
    .type stg_END_STM_WATCH_QUEUE_closure, @object
stg_END_STM_WATCH_QUEUE_closure:
    .quad stg_END_STM_WATCH_QUEUE_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_END_STM_WATCH_QUEUE_closure, .-stg_END_STM_WATCH_QUEUE_closure

    .balign 8
    .globl stg_END_STM_CHUNK_LIST_closure
    .type stg_END_STM_CHUNK_LIST_closure, @object
stg_END_STM_CHUNK_LIST_closure:
    .quad stg_END_STM_CHUNK_LIST_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_END_STM_CHUNK_LIST_closure, .-stg_END_STM_CHUNK_LIST_closure

    .balign 8
    .globl stg_NO_TREC_closure
    .type stg_NO_TREC_closure, @object
stg_NO_TREC_closure:
    .quad stg_NO_TREC_info
    .quad CCS_DONT_CARE
    .quad 0
    .size stg_NO_TREC_closure, .-stg_NO_TREC_closure
"#,
    options(att_syntax)
);

#[cfg(ghc_rts_profiling)]
core::arch::global_asm!(
    r#"
    .section .rodata
.Lstg_dead_thread_message:
    .asciz "stg_dead_thread entered!"
    .text
    .balign 8
    .quad 0
    .quad 0
    .quad 1
    .long 30
    .long 0
    .globl stg_dead_thread_info
    .type stg_dead_thread_info, @object
stg_dead_thread_info:
    leaq .Lstg_dead_thread_message(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2
    .size stg_dead_thread_info, .-stg_dead_thread_info
"#,
    options(att_syntax)
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .data
    .balign 8
    .globl stg_NO_FINALIZER_closure
    .type stg_NO_FINALIZER_closure, @object
stg_NO_FINALIZER_closure:
    .quad stg_NO_FINALIZER_info
    .size stg_NO_FINALIZER_closure, .-stg_NO_FINALIZER_closure

    .balign 8
    .globl stg_CLOSURE_TABLE_NULL_closure
    .type stg_CLOSURE_TABLE_NULL_closure, @object
stg_CLOSURE_TABLE_NULL_closure:
    .quad stg_CLOSURE_TABLE_NULL_info
    .size stg_CLOSURE_TABLE_NULL_closure, .-stg_CLOSURE_TABLE_NULL_closure

    .balign 8
    .globl stg_TIMEOUT_QUEUE_EMPTY_closure
    .type stg_TIMEOUT_QUEUE_EMPTY_closure, @object
stg_TIMEOUT_QUEUE_EMPTY_closure:
    .quad stg_TIMEOUT_QUEUE_EMPTY_info
    .size stg_TIMEOUT_QUEUE_EMPTY_closure, .-stg_TIMEOUT_QUEUE_EMPTY_closure

    .balign 8
    .globl stg_END_STM_WATCH_QUEUE_closure
    .type stg_END_STM_WATCH_QUEUE_closure, @object
stg_END_STM_WATCH_QUEUE_closure:
    .quad stg_END_STM_WATCH_QUEUE_info
    .size stg_END_STM_WATCH_QUEUE_closure, .-stg_END_STM_WATCH_QUEUE_closure

    .balign 8
    .globl stg_END_STM_CHUNK_LIST_closure
    .type stg_END_STM_CHUNK_LIST_closure, @object
stg_END_STM_CHUNK_LIST_closure:
    .quad stg_END_STM_CHUNK_LIST_info
    .size stg_END_STM_CHUNK_LIST_closure, .-stg_END_STM_CHUNK_LIST_closure

    .balign 8
    .globl stg_NO_TREC_closure
    .type stg_NO_TREC_closure, @object
stg_NO_TREC_closure:
    .quad stg_NO_TREC_info
    .size stg_NO_TREC_closure, .-stg_NO_TREC_closure
"#,
    options(att_syntax)
);
