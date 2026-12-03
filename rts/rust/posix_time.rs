use core::ffi::{c_int, c_long};
use core::mem::size_of;
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

const _: () = assert!(size_of::<Timespec>() == 16);

unsafe extern "C" {
    fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
    fn clock_getcpuclockid(pid: c_int, clock: *mut c_int) -> c_int;
    fn sysconf(name: c_int) -> c_long;
}

core::arch::global_asm!(".hidden ghc_rust_clock_time_ns");
core::arch::global_asm!(".hidden ghc_rust_thread_cpu_clock_usable");
core::arch::global_asm!(".hidden ghc_rust_process_cpu_clock_usable");

static THREAD_CLOCK_CHECKED: AtomicBool = AtomicBool::new(false);
static PROCESS_CLOCK_RESULT: AtomicI32 = AtomicI32::new(-2);

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_cpu_clock_usable() -> bool {
    if !THREAD_CLOCK_CHECKED.load(Ordering::Relaxed) {
        let mut clock = 0;
        if unsafe { clock_getcpuclockid(0, &raw mut clock) } != 0 {
            return false;
        }
        THREAD_CLOCK_CHECKED.store(true, Ordering::Relaxed);
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_process_cpu_clock_usable(sc_cputime: c_int) -> bool {
    let mut result = PROCESS_CLOCK_RESULT.load(Ordering::Relaxed);
    if result == -2 {
        result = unsafe { sysconf(sc_cputime) } as c_int;
        PROCESS_CLOCK_RESULT.store(result, Ordering::Relaxed);
    }
    result != -1
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clock_time_ns(clock: c_int, out: *mut u64) -> c_int {
    unsafe {
        let mut time = Timespec { sec: 0, nsec: 0 };
        let status = clock_gettime(clock, &raw mut time);
        if status == 0 {
            out.write(time.sec.wrapping_mul(1_000_000_000).wrapping_add(time.nsec) as u64);
        }
        status
    }
}
