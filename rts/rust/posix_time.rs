use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

const _: () = assert!(size_of::<Timespec>() == 16);

#[derive(Default)]
#[repr(C)]
struct Timeval {
    sec: c_long,
    usec: c_long,
}

#[derive(Default)]
#[repr(C)]
struct Rusage {
    utime: Timeval,
    stime: Timeval,
    _before_majflt: [c_long; 5],
    majflt: c_long,
    _after_majflt: [c_long; 8],
}

const _: () = assert!(size_of::<Timeval>() == 16 && offset_of!(Timeval, usec) == 8);
const _: () = assert!(size_of::<Rusage>() == 144 && offset_of!(Rusage, majflt) == 72);

unsafe extern "C" {
    fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
    fn clock_getcpuclockid(pid: c_int, clock: *mut c_int) -> c_int;
    fn sysconf(name: c_int) -> c_long;
    fn getrusage(who: c_int, usage: *mut Rusage) -> c_int;
    fn gettimeofday(time: *mut Timeval, zone: *mut c_void) -> c_int;
    fn sysErrorBelch(message: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
}

core::arch::global_asm!(".hidden ghc_rust_monotonic_ns");
core::arch::global_asm!(".hidden ghc_rust_elapsed_time");
core::arch::global_asm!(".hidden ghc_rust_thread_cpu_time");
core::arch::global_asm!(".hidden ghc_rust_process_cpu_time");
core::arch::global_asm!(".hidden ghc_rust_process_times");
core::arch::global_asm!(".hidden ghc_rust_unix_epoch_time");
core::arch::global_asm!(".hidden ghc_rust_page_faults");

// Note [Native Linux clock IDs]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// These values come from the x86-64 GNU/Linux time and resource headers.
// The Rust RTS selects this target in configure before compiling this module.
const CLOCK_REALTIME: c_int = 0;
const CLOCK_PROCESS_CPUTIME_ID: c_int = 2;
const CLOCK_THREAD_CPUTIME_ID: c_int = 3;
const CLOCK_BOOTTIME: c_int = 7;
const RUSAGE_SELF: c_int = 0;

static THREAD_CLOCK_CHECKED: AtomicBool = AtomicBool::new(false);
static PROCESS_CLOCK_RESULT: AtomicI32 = AtomicI32::new(-2);

/// Read a clock as nanoseconds. Retain the RTS diagnostic and exit hook.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_monotonic_ns(clock: c_int) -> u64 {
    let mut time = Timespec { sec: 0, nsec: 0 };
    unsafe {
        if clock_gettime(clock, &raw mut time) != 0 {
            sysErrorBelch(c"clock_gettime".as_ptr());
            stg_exit(1);
        }
    }
    time.sec.wrapping_mul(1_000_000_000).wrapping_add(time.nsec) as u64
}

/// Read elapsed process time in RTS nanoseconds.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_elapsed_time(clock: c_int) -> i64 {
    ghc_rust_monotonic_ns(clock) as i64
}

/// Check CPU clock support before the first thread clock read.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_thread_cpu_time(clock: c_int) -> i64 {
    if !THREAD_CLOCK_CHECKED.load(Ordering::Relaxed) {
        let mut id = 0;
        unsafe {
            if clock_getcpuclockid(0, &raw mut id) != 0 {
                sysErrorBelch(c"getCurrentThreadCPUTime: no supported".as_ptr());
                stg_exit(1);
            }
        }
        THREAD_CLOCK_CHECKED.store(true, Ordering::Relaxed);
    }
    ghc_rust_monotonic_ns(clock) as i64
}

/// Use the process CPU clock when available. Otherwise add user and system time.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_process_cpu_time(sc_cputime: c_int, clock: c_int, who: c_int) -> i64 {
    let mut result = PROCESS_CLOCK_RESULT.load(Ordering::Relaxed);
    if result == -2 {
        result = unsafe { sysconf(sc_cputime) } as c_int;
        PROCESS_CLOCK_RESULT.store(result, Ordering::Relaxed);
    }
    if result != -1 {
        return ghc_rust_monotonic_ns(clock) as i64;
    }
    let usage = read_rusage(who);
    usage
        .utime
        .sec
        .wrapping_add(usage.stime.sec)
        .wrapping_mul(1_000_000_000)
        .wrapping_add(
            usage
                .utime
                .usec
                .wrapping_add(usage.stime.usec)
                .wrapping_mul(1_000),
        )
}

/// Store the CPU sample before calling the public elapsed-time entry.
///
/// # Safety
///
/// Both output pointers must be writable. They can refer to the same word.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_process_times(
    user: *mut i64,
    elapsed: *mut i64,
    sc_cputime: c_int,
    clock: c_int,
    who: c_int,
    elapsed_clock: c_int,
) {
    unsafe {
        user.write(ghc_rust_process_cpu_time(sc_cputime, clock, who));
        elapsed.write(ghc_rust_elapsed_time(elapsed_clock));
    }
}

fn read_rusage(who: c_int) -> Rusage {
    let mut usage = Rusage::default();
    unsafe { getrusage(who, &raw mut usage) };
    usage
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_unix_epoch_time(sec: *mut u64, nsec: *mut u32) {
    let mut time = Timeval::default();
    unsafe { gettimeofday(&raw mut time, ptr::null_mut()) };
    unsafe {
        sec.write(time.sec as u64);
        nsec.write(time.usec.wrapping_mul(1_000) as u32);
    }
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_page_faults(who: c_int) -> u64 {
    read_rusage(who).majflt as u64
}

#[unsafe(export_name = "getCurrentThreadCPUTime")]
pub extern "C" fn get_current_thread_cpu_time() -> i64 {
    ghc_rust_monotonic_ns(CLOCK_THREAD_CPUTIME_ID) as i64
}

#[unsafe(export_name = "getProcessCPUTime")]
pub extern "C" fn get_process_cpu_time() -> i64 {
    ghc_rust_monotonic_ns(CLOCK_PROCESS_CPUTIME_ID) as i64
}

#[unsafe(export_name = "getMonotonicTime")]
pub extern "C" fn get_monotonic_time() -> i64 {
    ghc_rust_monotonic_ns(CLOCK_BOOTTIME) as i64
}

#[unsafe(export_name = "getHighResolutionTime")]
pub extern "C" fn get_high_resolution_time() -> i64 {
    get_monotonic_time()
}

#[unsafe(export_name = "getWallClockTime")]
pub extern "C" fn get_wall_clock_time() -> i64 {
    ghc_rust_monotonic_ns(CLOCK_REALTIME) as i64
}

#[unsafe(export_name = "getMonotonicNSec")]
pub extern "C" fn get_monotonic_nsec() -> u64 {
    get_monotonic_time() as u64
}

#[unsafe(export_name = "getProcessElapsedTime")]
pub extern "C" fn get_process_elapsed_time() -> i64 {
    get_monotonic_time()
}

#[unsafe(export_name = "getPageFaults")]
pub extern "C" fn get_page_faults() -> c_long {
    ghc_rust_page_faults(RUSAGE_SELF) as c_long
}
