use core::ffi::c_int;
use core::mem::size_of;

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

const _: () = assert!(size_of::<Timespec>() == 16);

unsafe extern "C" {
    fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
}

core::arch::global_asm!(".hidden ghc_rust_monotonic_time_ns");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_monotonic_time_ns(clock: c_int, out: *mut u64) -> c_int {
    unsafe {
        let mut time = Timespec { sec: 0, nsec: 0 };
        let status = clock_gettime(clock, &raw mut time);
        if status == 0 {
            out.write(time.sec.wrapping_mul(1_000_000_000).wrapping_add(time.nsec) as u64);
        }
        status
    }
}
