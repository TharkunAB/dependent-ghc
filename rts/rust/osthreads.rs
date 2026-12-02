use core::mem::{offset_of, size_of};

const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

const _: () = {
    assert!(size_of::<Timespec>() == 16);
    assert!(offset_of!(Timespec, tv_nsec) == 8);
};

// Note [Condition deadline arithmetic]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// C reads the condition clock. Rust adds the RTS duration and normalizes
// nanoseconds. The seconds addition uses the native x86-64 unsigned result.
core::arch::global_asm!(".hidden ghc_rust_condition_deadline");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_deadline(ts: *mut Timespec, timeout: i64) {
    unsafe {
        let seconds = timeout / NANOSECONDS_PER_SECOND;
        let remainder = timeout % NANOSECONDS_PER_SECOND;
        let nanos = (*ts).tv_nsec.wrapping_add(remainder);
        let carry = nanos / NANOSECONDS_PER_SECOND;
        (*ts).tv_sec = ((*ts).tv_sec as u64)
            .wrapping_add(seconds as u64)
            .wrapping_add(carry as u64) as i64;
        (*ts).tv_nsec = nanos % NANOSECONDS_PER_SECOND;
    }
}
