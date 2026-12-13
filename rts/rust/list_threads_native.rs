#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

include!(env!("LIST_THREADS_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static ghc_hs_iface: *mut u8;
    #[cfg(ghc_rts_threaded)]
    static mut sched_mutex: u8;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn allocateMutArrPtrs(
        cap: *mut c_void,
        count: usize,
        initial: *mut c_void,
        ccs: *mut c_void,
    ) -> *mut u8;
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

// Note [Thread list snapshot]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Threaded ways hold the scheduler lock while counting and copying lists.
// The vanilla way has one capability and needs no scheduler lock.
// The new array is a generation-zero allocation, so it needs no card barrier.
// The allocator can report failure. The STG entry raises heap overflow then.

/// Return an array of the currently tracked Haskell threads.
///
/// # Safety
///
/// `cap` must be a live capability. Generation lists must be initialized.
/// The scheduler mutex must be initialized in threaded ways.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn listThreads(cap: *mut u8) -> *mut u8 {
    unsafe {
        #[cfg(ghc_rts_threaded)]
        let mutex = (&raw mut sched_mutex).cast();
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_lock(mutex) != 0 {
            barf(c"listThreads: scheduler lock failed".as_ptr());
        }
        let count = ptr::addr_of!(RtsFlags)
            .cast::<u8>()
            .add(FLAGS_GENERATIONS)
            .cast::<u32>()
            .read() as usize;
        let end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        let base = generations;
        let mut threads = 0usize;
        for g in 0..count {
            let generation = base.add(g * GENERATION_BYTES);
            let mut tso = read_ptr(generation, GEN_THREADS);
            while tso != end {
                threads = threads
                    .checked_add(1)
                    .unwrap_or_else(|| barf(c"listThreads: thread count overflow".as_ptr()));
                tso = read_ptr(tso, TSO_GLOBAL_LINK);
            }
        }
        let ccs = read_ptr(cap, CAP_REG_CCCS);
        let array = allocateMutArrPtrs(cap.cast(), threads, ptr::null_mut(), ccs.cast());
        if !array.is_null() {
            let payload = array.add(MUT_ARR_PAYLOAD).cast::<*mut u8>();
            let mut index = 0usize;
            for g in 0..count {
                let generation = base.add(g * GENERATION_BYTES);
                let mut tso = read_ptr(generation, GEN_THREADS);
                while tso != end && index < threads {
                    payload.add(index).write(tso);
                    index += 1;
                    tso = read_ptr(tso, TSO_GLOBAL_LINK);
                }
            }
        }
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_unlock(mutex) != 0 {
            barf(c"listThreads: scheduler unlock failed".as_ptr());
        }
        array
    }
}

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_listThreadszh
    .type stg_listThreadszh, @function
stg_listThreadszh:
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call listThreads@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Llist_threads_heap_overflow
    movq %rax, %rbx
    jmp *(%rbp)
.Llist_threads_heap_overflow:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {heap_overflow_offset}(%r11), %rbx
    jmp stg_raisezh@PLT
    .size stg_listThreadszh, .-stg_listThreadszh
"#,
    cap_reg_offset = const CAP_REG_OFFSET,
    heap_overflow_offset = const IFACE_HEAP_OVERFLOW,
    options(att_syntax)
);
