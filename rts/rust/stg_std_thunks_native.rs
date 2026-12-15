// Native nonprofiling standard thunks.
//
// Note [Native standard thunk stack]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A selector stores its index in the info table layout word. R1 is rbx.
// Sp is rbp. SpLim is r15. BaseReg is r13. A return frame stores a zero
// bitmap and the RET_SMALL type before its entry code.

#[cfg(not(ghc_rts_profiling))]
macro_rules! selector_noupd {
    ($name:literal, $index:literal, $field:literal) => {
        core::arch::global_asm!(
            concat!(
                ".text\n.balign 8\n",
                ".quad ",
                stringify!($index),
                "\n.long 22\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq -8(%rbp), %rax\ncmpq %r15, %rax\njb 3f\n",
                "movq 16(%rbx), %rax\ntestb $7, %al\njnz 2f\n",
                "leaq 1f(%rip), %r11\nmovq %r11, -8(%rbp)\n",
                "movq %rax, %rbx\nsubq $8, %rbp\n",
                "movq (%rax), %rax\njmp *%rax\n",
                ".balign 8\n.quad 0\n.long 30\n.long 0\n",
                "1:\naddq $8, %rbp\nmovq %rbx, %rax\n",
                "2:\nandq $-8, %rax\nmovq ",
                stringify!($field),
                "(%rax), %rbx\n",
                "jmp stg_ap_0_fast@PLT\n",
                "3:\njmp *-16(%r13)\n",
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

#[cfg(not(ghc_rts_profiling))]
macro_rules! selector_upd {
    ($name:literal, $index:literal, $field:literal) => {
        core::arch::global_asm!(
            concat!(
                ".text\n.balign 8\n",
                ".quad ",
                stringify!($index),
                "\n.long 22\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq -24(%rbp), %rax\ncmpq %r15, %rax\njb 3f\n",
                "movq stg_upd_frame_info@GOTPCREL(%rip), %r11\n",
                "movq %r11, -16(%rbp)\nmovq %rbx, -8(%rbp)\n",
                "movq 16(%rbx), %rax\ntestb $7, %al\njnz 2f\n",
                "leaq 1f(%rip), %r11\nmovq %r11, -24(%rbp)\n",
                "movq %rax, %rbx\nsubq $24, %rbp\n",
                "movq (%rax), %rax\njmp *%rax\n",
                ".balign 8\n.quad 0\n.long 30\n.long 0\n",
                "1:\naddq $24, %rbp\nmovq %rbx, %rax\n",
                "2:\nandq $-8, %rax\nmovq ",
                stringify!($field),
                "(%rax), %rbx\n",
                "subq $16, %rbp\njmp stg_ap_0_fast@PLT\n",
                "3:\njmp *-16(%r13)\n",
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

selector_upd!("stg_sel_0_upd", 0, 8);
selector_noupd!("stg_sel_0_noupd", 0, 8);
selector_upd!("stg_sel_1_upd", 1, 16);
selector_noupd!("stg_sel_1_noupd", 1, 16);
selector_upd!("stg_sel_2_upd", 2, 24);
selector_noupd!("stg_sel_2_noupd", 2, 24);
selector_upd!("stg_sel_3_upd", 3, 32);
selector_noupd!("stg_sel_3_noupd", 3, 32);
selector_upd!("stg_sel_4_upd", 4, 40);
selector_noupd!("stg_sel_4_noupd", 4, 40);
selector_upd!("stg_sel_5_upd", 5, 48);
selector_noupd!("stg_sel_5_noupd", 5, 48);
selector_upd!("stg_sel_6_upd", 6, 56);
selector_noupd!("stg_sel_6_noupd", 6, 56);
selector_upd!("stg_sel_7_upd", 7, 64);
selector_noupd!("stg_sel_7_noupd", 7, 64);
selector_upd!("stg_sel_8_upd", 8, 72);
selector_noupd!("stg_sel_8_noupd", 8, 72);
selector_upd!("stg_sel_9_upd", 9, 80);
selector_noupd!("stg_sel_9_noupd", 9, 80);
selector_upd!("stg_sel_10_upd", 10, 88);
selector_noupd!("stg_sel_10_noupd", 10, 88);
selector_upd!("stg_sel_11_upd", 11, 96);
selector_noupd!("stg_sel_11_noupd", 11, 96);
selector_upd!("stg_sel_12_upd", 12, 104);
selector_noupd!("stg_sel_12_noupd", 12, 104);
selector_upd!("stg_sel_13_upd", 13, 112);
selector_noupd!("stg_sel_13_noupd", 13, 112);
selector_upd!("stg_sel_14_upd", 14, 120);
selector_noupd!("stg_sel_14_noupd", 14, 120);
selector_upd!("stg_sel_15_upd", 15, 128);
selector_noupd!("stg_sel_15_noupd", 15, 128);

#[cfg(not(ghc_rts_profiling))]
macro_rules! ap_update {
    ($name:literal, $count:literal, $kind:literal, $load:literal, $fast:literal) => {
        core::arch::global_asm!(
            concat!(
                ".text\n.balign 8\n",
                ".quad ",
                stringify!($count),
                "\n.long ",
                stringify!($kind),
                "\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq -16(%rbp), %rax\ncmpq %r15, %rax\njb 1f\n",
                "movq stg_upd_frame_info@GOTPCREL(%rip), %r11\n",
                "movq %r11, -16(%rbp)\nmovq %rbx, -8(%rbp)\n",
                $load,
                "movq 16(%rbx), %rbx\nsubq $16, %rbp\n",
                "jmp ",
                $fast,
                "@PLT\n",
                "1:\njmp *-16(%r13)\n",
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

ap_update!("stg_ap_1_upd", 1, 16, "", "stg_ap_0_fast");
ap_update!(
    "stg_ap_2_upd",
    2,
    18,
    "movq 24(%rbx), %r14\n",
    "stg_ap_p_fast"
);
ap_update!(
    "stg_ap_3_upd",
    3,
    15,
    "movq 32(%rbx), %rsi\nmovq 24(%rbx), %r14\n",
    "stg_ap_pp_fast"
);
ap_update!(
    "stg_ap_4_upd",
    4,
    15,
    "movq 40(%rbx), %rdi\nmovq 32(%rbx), %rsi\nmovq 24(%rbx), %r14\n",
    "stg_ap_ppp_fast"
);
ap_update!(
    "stg_ap_5_upd",
    5,
    15,
    "movq 48(%rbx), %r8\nmovq 40(%rbx), %rdi\nmovq 32(%rbx), %rsi\nmovq 24(%rbx), %r14\n",
    "stg_ap_pppp_fast"
);
ap_update!(
    "stg_ap_6_upd",
    6,
    15,
    "movq 56(%rbx), %r9\nmovq 48(%rbx), %r8\nmovq 40(%rbx), %rdi\nmovq 32(%rbx), %rsi\nmovq 24(%rbx), %r14\n",
    "stg_ap_ppppp_fast"
);

// The sixth argument of the seven-word thunk sits above its update frame.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 7
    .long 15
    .long 0
    .globl stg_ap_7_upd_info
    .type stg_ap_7_upd_info, @object
stg_ap_7_upd_info:
    leaq -24(%rbp), %rax
    cmpq %r15, %rax
    jb 1f
    movq stg_upd_frame_info@GOTPCREL(%rip), %r11
    movq %r11, -16(%rbp)
    movq %rbx, -8(%rbp)
    movq 56(%rbx), %r9
    movq 48(%rbx), %r8
    movq 40(%rbx), %rdi
    movq 32(%rbx), %rsi
    movq 24(%rbx), %r14
    movq 64(%rbx), %rax
    movq %rax, -24(%rbp)
    movq 16(%rbx), %rbx
    subq $24, %rbp
    jmp stg_ap_pppppp_fast@PLT
1:
    jmp *-16(%r13)
    .size stg_ap_7_upd_info, .-stg_ap_7_upd_info
"#,
    options(att_syntax)
);

#[cfg(not(ghc_rts_profiling))]
macro_rules! unpack_cstring {
    ($name:literal, $iface_offset:literal) => {
        core::arch::global_asm!(
            concat!(
                ".text\n.balign 8\n",
                ".quad 0\n.long 21\n.long 0\n",
                ".globl ",
                $name,
                "_info\n.type ",
                $name,
                "_info, @object\n",
                $name,
                "_info:\n",
                "leaq -16(%rbp), %rax\ncmpq %r15, %rax\njb 2f\n",
                "subq $8, %rsp\nmovq %r13, %rdi\nmovq %rbx, %rsi\n",
                "call newCAF@PLT\naddq $8, %rsp\n",
                "testq %rax, %rax\njz 1f\n",
                "movq stg_bh_upd_frame_info@GOTPCREL(%rip), %r11\n",
                "movq %r11, -16(%rbp)\nmovq %rax, -8(%rbp)\n",
                "movq 32(%rbx), %r14\nsubq $16, %rbp\n",
                "movq ghc_hs_iface@GOTPCREL(%rip), %r11\nmovq (%r11), %rax\n",
                "jmp *",
                stringify!($iface_offset),
                "(%rax)\n",
                "1:\njmp stg_ap_0_fast@PLT\n",
                "2:\njmp *-16(%r13)\n",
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

unpack_cstring!("stg_unpack_cstring", 400);
unpack_cstring!("stg_unpack_cstring_utf8", 408);
