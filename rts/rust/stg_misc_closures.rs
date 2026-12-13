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
    "stg_ARR_WORDS",
    0,
    0,
    42,
    "ARR_WORDS object (%p) entered!",
    "ARR_WORDS",
    "ARR_WORDS"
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
    "stg_SMALL_MUT_ARR_PTRS_DIRTY",
    0,
    0,
    60,
    "SMALL_MUT_ARR_PTRS_DIRTY object (%p) entered!",
    "SMALL_MUT_ARR_PTRS_DIRTY",
    "SMALL_MUT_ARR_PTRS_DIRTY"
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
"#,
    options(att_syntax)
);
