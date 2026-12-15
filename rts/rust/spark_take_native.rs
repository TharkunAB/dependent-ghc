#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
#[cfg(ghc_rts_threaded)]
use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("SPARK_TAKE_LAYOUT_RS"));

unsafe extern "C" {
    static mut ghc_hs_iface: *mut u8;
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" {
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static closure_flags: u16;
    fn stealWSDeque_(pool: *mut c_void) -> *mut u8;
    fn looksEmptyWSDeque(pool: *mut u8) -> bool;
    fn dequeElements(pool: *mut u8) -> isize;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn count_capabilities() -> u32 {
    unsafe { AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed) }
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn pool(cap: *mut u8) -> *mut u8 {
    unsafe { read(cap, CAP_SPARKS) }
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn fizzled(spark: *mut u8) -> bool {
    if spark.addr() & CLOSURE_TAG_MASK != 0 {
        return true;
    }
    unsafe {
        let info: *const u8 = read(spark, 0);
        let kind = info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize;
        kind >= CLOSURE_TYPE_COUNT
            || (&raw const closure_flags).add(kind).read() & (NON_SPARKABLE_FLAG as u16) != 0
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn take_useful(cap: *mut u8, source: *mut u8) -> *mut u8 {
    unsafe {
        loop {
            let spark = stealWSDeque_(pool(source).cast());
            if spark.is_null() {
                return spark;
            }
            if !fizzled(spark) {
                return spark;
            }
            let counter = cap.add(CAP_SPARK_FIZZLED).cast::<usize>();
            counter.write(counter.read().wrapping_add(1));
        }
    }
}

// Note [Spark selection]
// ~~~~~~~~~~~~~~~~~~~~~~
// A capability first takes a useful spark from its own pool. It then checks
// other capability pools in number order. A failed steal can be a race, so
// retry when a pool still appears nonempty.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn findSpark(cap: *mut u8) -> *mut u8 {
    unsafe {
        if read::<u32>(cap, CAP_RUN_QUEUE_COUNT) != 0
            || AtomicU32::from_ptr(cap.add(CAP_RETURNING_TASK_COUNT).cast()).load(Ordering::Relaxed)
                != 0
        {
            return core::ptr::null_mut();
        }
        loop {
            let mut retry = false;
            let spark = take_useful(cap, cap);
            if !spark.is_null() {
                let counter = cap.add(CAP_SPARK_CONVERTED).cast::<usize>();
                counter.write(counter.read().wrapping_add(1));
                return spark;
            }
            if !looksEmptyWSDeque(pool(cap)) {
                retry = true;
            }
            let count = count_capabilities();
            if count <= 1 {
                return core::ptr::null_mut();
            }
            for index in 0..count {
                let robbed = capabilities.add(index as usize).read();
                if robbed == cap || looksEmptyWSDeque(pool(robbed)) {
                    continue;
                }
                let spark = take_useful(cap, robbed);
                if !spark.is_null() {
                    let counter = cap.add(CAP_SPARK_CONVERTED).cast::<usize>();
                    counter.write(counter.read().wrapping_add(1));
                    return spark;
                }
                if !looksEmptyWSDeque(pool(robbed)) {
                    retry = true;
                }
            }
            if !retry {
                return core::ptr::null_mut();
            }
        }
    }
}

#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn anySparks() -> bool {
    unsafe {
        for index in 0..count_capabilities() {
            let cap = capabilities.add(index as usize).read();
            if !looksEmptyWSDeque(pool(cap)) {
                return true;
            }
        }
        false
    }
}

#[repr(C)]
struct SparkResult {
    found: usize,
    value: *mut u8,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_spark(base: *mut u8) -> SparkResult {
    unsafe {
        #[cfg(ghc_rts_threaded)]
        {
            let cap = base.sub(CAP_REG_OFFSET);
            let spark = findSpark(cap);
            if !spark.is_null() {
                return SparkResult {
                    found: 1,
                    value: spark,
                };
            }
        }
        #[cfg(not(ghc_rts_threaded))]
        let _ = base;
        SparkResult {
            found: 0,
            value: read(ghc_hs_iface, IFACE_FALSE),
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_num_sparks(base: *mut u8) -> usize {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        let cap = base.sub(CAP_REG_OFFSET);
        return dequeElements(pool(cap)) as usize;
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        let _ = base;
        0
    }
}

core::arch::global_asm!(
    r#"
    .text
    .hidden ghc_rust_get_spark
    .hidden ghc_rust_num_sparks
    .globl stg_getSparkzh
    .type stg_getSparkzh, @function
stg_getSparkzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_get_spark@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_getSparkzh, .-stg_getSparkzh

    .globl stg_numSparkszh
    .type stg_numSparkszh, @function
stg_numSparkszh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_num_sparks@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_numSparkszh, .-stg_numSparkszh
"#,
    options(att_syntax)
);
