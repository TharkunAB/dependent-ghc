#![no_std]

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("STM_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static stg_TREC_HEADER_info: u8;
}

// Note [Native STM TVar primops]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The transactional reads and writes use the STM transaction record in the
// current TSO. The native STM functions update that record and can allocate.
// Check the nursery before each call. A GC frame keeps the TVar and value
// pointers live and restarts the entry after collection.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stm_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { base.add(REG_CURRENT_NURSERY).cast::<*mut u8>().read() };
    let link = unsafe { nursery.add(NURSERY_LINK).cast::<*mut u8>().read() };
    if link.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stm_read_tvar_io(tvar: *const u8) -> *mut c_void {
    let current = unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast_mut().cast()) };
    loop {
        let value: *mut c_void = current.load(Ordering::Acquire);
        let closure = value.map_addr(|address| address & !7);
        let info = unsafe { closure.cast::<*mut u8>().read() };
        if info != (&raw const stg_TREC_HEADER_info).cast_mut() {
            return value;
        }
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_stm_gc_needed",
    ".hidden ghc_rust_stm_read_tvar_io",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_readTVarIOzh
    .type stg_readTVarIOzh, @function
stg_readTVarIOzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_stm_read_tvar_io@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_readTVarIOzh, .-stg_readTVarIOzh

    .globl stg_readTVarzh
    .type stg_readTVarzh, @function
stg_readTVarzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lstm_read_gc
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rdx
    subq $8, %rsp
    call stmReadTVar@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lstm_read_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lstm_read_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_readTVarzh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_readTVarzh, .-stg_readTVarzh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lstm_read_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11

    .globl stg_writeTVarzh
    .type stg_writeTVarzh, @function
stg_writeTVarzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lstm_write_gc
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rdx
    movq %r14, %rcx
    subq $8, %rsp
    call stmWriteTVar@PLT
    addq $8, %rsp
    jmp *(%rbp)
.Lstm_write_gc:
    movq $0, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Lstm_write_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_writeTVarzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_writeTVarzh, .-stg_writeTVarzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lstm_write_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_trec = const TSO_TREC,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);

// Note [Native STM return frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The return entries keep the Cmm frame types and pointer layouts. The
// scheduler, stack scanner, and exception unwinder read those layouts.
// stg_retryzh saves the STG thread state before the native stack scan.
// The startup helpers restore Sp, Hp, and SpLim if the scan moves the stack.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0x43
    .long {catch_retry_type}
    .long 0
    .globl stg_catch_retry_frame_info
    .type stg_catch_retry_frame_info, @function
stg_catch_retry_frame_info:
    cmpq $1, {retry_running}(%rbp)
    je .Lcatch_retry_return
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    movq {trec_outer}(%rsi), %r14
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call stmCommitNestedTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %r14, {tso_trec}(%r11)
    testq %rax, %rax
    je .Lcatch_retry_abort
.Lcatch_retry_return:
    addq ${retry_size}, %rbp
    jmp *(%rbp)
.Lcatch_retry_abort:
    addq ${retry_size}, %rbp
    jmp stg_abort@PLT
    .size stg_catch_retry_frame_info, .-stg_catch_retry_frame_info

    .balign 8
    .quad 2
    .long {atom_type}
    .long 0
    .globl stg_atomically_frame_info
    .type stg_atomically_frame_info, @function
stg_atomically_frame_info:
    movq %rbx, {atom_result}(%rbp)
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call stmCommitTransaction@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Latomically_committed
    leaq -{cap_reg_offset}(%r13), %rdi
    leaq stg_NO_TREC_closure(%rip), %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    movq {atom_code}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
.Latomically_committed:
    movq {current_tso}(%r13), %r11
    leaq stg_NO_TREC_closure(%rip), %rax
    movq %rax, {tso_trec}(%r11)
    addq ${atom_size}, %rbp
    jmp *(%rbp)
    .size stg_atomically_frame_info, .-stg_atomically_frame_info

    .balign 8
    .quad 2
    .long {atom_type}
    .long 0
    .globl stg_atomically_waiting_frame_info
    .type stg_atomically_waiting_frame_info, @function
stg_atomically_waiting_frame_info:
    movq {atom_code}(%rbp), %rbx
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    subq $8, %rsp
    call stmReWait@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Latomically_keep_waiting
    leaq -{cap_reg_offset}(%r13), %rdi
    leaq stg_NO_TREC_closure(%rip), %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    leaq stg_atomically_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq {atom_code}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
.Latomically_keep_waiting:
    jmp stg_block_noregs@PLT
    .size stg_atomically_waiting_frame_info, .-stg_atomically_waiting_frame_info

    .balign 8
    .quad 2
    .long {catch_stm_type}
    .long 0
    .globl stg_catch_stm_frame_info
    .type stg_catch_stm_frame_info, @function
stg_catch_stm_frame_info:
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    movq {trec_outer}(%rsi), %r14
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call stmCommitNestedTransaction@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Lcatch_stm_restart
    movq {current_tso}(%r13), %r11
    movq %r14, {tso_trec}(%r11)
    addq ${catch_stm_size}, %rbp
    jmp *(%rbp)
.Lcatch_stm_restart:
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    movq {catch_stm_code}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
    .size stg_catch_stm_frame_info, .-stg_catch_stm_frame_info

    .globl stg_atomicallyzh
    .type stg_atomicallyzh, @function
stg_atomicallyzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Latomically_gc
    leaq -{atom_size}(%rbp), %rax
    cmpq %r15, %rax
    jb .Latomically_gc
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rax
    leaq stg_NO_TREC_closure(%rip), %r10
    cmpq %r10, %rax
    jne .Latomically_nested
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rax, %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    subq ${atom_size}, %rbp
    leaq stg_atomically_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, {atom_code}(%rbp)
    leaq stg_NO_TREC_closure(%rip), %rax
    movq %rax, {atom_result}(%rbp)
    jmp stg_ap_v_fast@PLT
.Latomically_nested:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {iface_nested}(%r11), %rbx
    jmp stg_raisezh@PLT
.Latomically_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Latomically_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_atomicallyzh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_atomicallyzh, .-stg_atomicallyzh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Latomically_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11

    .globl stg_catchSTMzh
    .type stg_catchSTMzh, @function
stg_catchSTMzh:
    leaq -{catch_stm_size}(%rbp), %rax
    cmpq %r15, %rax
    jb .Lcatch_stm_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    subq ${catch_stm_size}, %rbp
    leaq stg_catch_stm_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, {catch_stm_code}(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_ap_v_fast@PLT
.Lcatch_stm_gc:
    subq $32, %rbp
    leaq .Lcatch_stm_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_catchSTMzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_catchSTMzh, .-stg_catchSTMzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lcatch_stm_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .globl stg_catchRetryzh
    .type stg_catchRetryzh, @function
stg_catchRetryzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lcatch_retry_gc
    leaq -{retry_size}(%rbp), %rax
    cmpq %r15, %rax
    jb .Lcatch_retry_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    subq ${retry_size}, %rbp
    leaq stg_catch_retry_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq $0, {retry_running}(%rbp)
    movq %rbx, 16(%rbp)
    movq %r14, {retry_alt}(%rbp)
    jmp stg_ap_v_fast@PLT
.Lcatch_retry_gc:
    movq $0, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Lcatch_retry_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_catchRetryzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_catchRetryzh, .-stg_catchRetryzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lcatch_retry_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .globl stg_retryzh
    .type stg_retryzh, @function
stg_retryzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lretry_gc
.Lretry_scan:
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    subq $8, %rsp
    call findRetryFrameHelper@PLT
    addq $8, %rsp
    movq %rax, %r14
    subq $40, %rsp
    movq %r13, %rdi
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq 0(%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    addq $40, %rsp
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rbx
    movq {trec_outer}(%rbx), %r10
    cmpq ${catch_retry_type}, %r14
    jne .Lretry_atomically
    cmpq $0, {retry_running}(%rbp)
    jne .Lretry_outer
    movq %r10, %r14
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call stmAbortTransaction@PLT
    addq $8, %rsp
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call stmFreeAbortedTRec@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %r14, {tso_trec}(%r11)
    movq $1, {retry_running}(%rbp)
    movq {retry_alt}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
.Lretry_outer:
    addq ${retry_size}, %rbp
    jmp .Lretry_scan
.Lretry_atomically:
    movq %r10, %r14
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    movq %rbx, %rdx
    subq $8, %rsp
    call stmWait@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lretry_wait
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    movq {atom_code}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
.Lretry_wait:
    leaq stg_atomically_waiting_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, %rsi
    jmp stg_block_stmwait@PLT
.Lretry_gc:
    movq $0, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lretry_gc_info(%rip), %rax
    movq %rax, (%rbp)
    leaq stg_retryzh(%rip), %rax
    movq %rax, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_retryzh, .-stg_retryzh

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lretry_gc_info:
    movq 8(%rbp), %r11
    addq $16, %rbp
    jmp *%r11
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_trec = const TSO_TREC,
    trec_outer = const TREC_OUTER,
    cap_reg_offset = const CAP_REG_OFFSET,
    atom_type = const ATOM_FRAME_TYPE,
    catch_stm_type = const CATCH_STM_FRAME_TYPE,
    catch_retry_type = const CATCH_RETRY_FRAME_TYPE,
    atom_size = const ATOM_FRAME_SIZE,
    catch_stm_size = const CATCH_STM_FRAME_SIZE,
    retry_size = const CATCH_RETRY_FRAME_SIZE,
    atom_code = const ATOM_CODE,
    atom_result = const ATOM_RESULT,
    catch_stm_code = const CATCH_STM_CODE,
    retry_running = const CATCH_RETRY_RUNNING_ALT,
    retry_alt = const CATCH_RETRY_ALT,
    iface_nested = const IFACE_NESTED_ATOMICALLY,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
