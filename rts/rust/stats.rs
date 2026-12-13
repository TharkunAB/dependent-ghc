use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use crate::posix_time::{get_high_resolution_time, get_process_cpu_time};

core::arch::global_asm!(".hidden ghc_rust_stats_times");
core::arch::global_asm!(".hidden ghc_rust_stats_accumulate_gc");

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct GcDetails {
    generation: u32,
    threads: u32,
    allocated_bytes: u64,
    live_bytes: u64,
    large_objects_bytes: u64,
    compact_bytes: u64,
    slop_bytes: u64,
    mem_in_use_bytes: u64,
    copied_bytes: u64,
    block_fragmentation_bytes: u64,
    par_max_copied_bytes: u64,
    par_balanced_copied_bytes: u64,
    sync_elapsed_ns: i64,
    cpu_ns: i64,
    elapsed_ns: i64,
    nonmoving_gc_sync_cpu_ns: i64,
    nonmoving_gc_sync_elapsed_ns: i64,
    nonmoving_gc_cpu_ns: i64,
    nonmoving_gc_elapsed_ns: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct RtsStats {
    gcs: u32,
    major_gcs: u32,
    allocated_bytes: u64,
    max_live_bytes: u64,
    max_large_objects_bytes: u64,
    max_compact_bytes: u64,
    max_slop_bytes: u64,
    max_mem_in_use_bytes: u64,
    cumulative_live_bytes: u64,
    copied_bytes: u64,
    par_copied_bytes: u64,
    cumulative_par_max_copied_bytes: u64,
    cumulative_par_balanced_copied_bytes: u64,
    init_cpu_ns: i64,
    init_elapsed_ns: i64,
    mutator_cpu_ns: i64,
    mutator_elapsed_ns: i64,
    gc_cpu_ns: i64,
    gc_elapsed_ns: i64,
    gc_sync_elapsed_ns: i64,
    cpu_ns: i64,
    elapsed_ns: i64,
    gc: GcDetails,
    any_work: u64,
    scav_find_work: u64,
    max_n_todo_overflow: u64,
    nonmoving_gc_sync_cpu_ns: i64,
    nonmoving_gc_sync_elapsed_ns: i64,
    nonmoving_gc_sync_max_elapsed_ns: i64,
    nonmoving_gc_cpu_ns: i64,
    nonmoving_gc_elapsed_ns: i64,
    nonmoving_gc_max_elapsed_ns: i64,
}

const _: () = {
    assert!(size_of::<GcDetails>() == 144);
    assert!(size_of::<RtsStats>() == 384);
    assert!(offset_of!(RtsStats, allocated_bytes) == 8);
    assert!(offset_of!(RtsStats, gc) == 168);
    assert!(offset_of!(RtsStats, any_work) == 312);
    assert!(offset_of!(RtsStats, nonmoving_gc_sync_cpu_ns) == 336);
};

static STATS_LOCK: AtomicBool = AtomicBool::new(false);
static START_INIT_CPU: AtomicI64 = AtomicI64::new(0);
static START_INIT_ELAPSED: AtomicI64 = AtomicI64::new(0);
static END_INIT_CPU: AtomicI64 = AtomicI64::new(0);
static END_INIT_ELAPSED: AtomicI64 = AtomicI64::new(0);
static mut STATS: RtsStats = unsafe { core::mem::zeroed() };

struct StatsLock;

impl StatsLock {
    fn acquire() -> Self {
        while STATS_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for StatsLock {
    fn drop(&mut self) {
        STATS_LOCK.store(false, Ordering::Release);
    }
}

// Note [Native statistics state]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The RTS initializes the statistics before it starts a Haskell thread.
// A caller copies the record while the lock is held. It adds current CPU
// and elapsed time after the copy. GC accounting must update the same record.

/// Reset statistics before RTS initialization.
///
/// # Safety
///
/// The caller must stop other RTS statistics users.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initStats0() {
    let _guard = StatsLock::acquire();
    unsafe { STATS = core::mem::zeroed() };
    START_INIT_CPU.store(0, Ordering::Relaxed);
    START_INIT_ELAPSED.store(0, Ordering::Relaxed);
    END_INIT_CPU.store(0, Ordering::Relaxed);
    END_INIT_ELAPSED.store(0, Ordering::Relaxed);
}

/// Save the start time of RTS initialization.
#[unsafe(no_mangle)]
pub extern "C" fn stat_startInit() {
    START_INIT_CPU.store(get_process_cpu_time(), Ordering::Relaxed);
    START_INIT_ELAPSED.store(get_high_resolution_time(), Ordering::Relaxed);
}

/// Save the end time of RTS initialization.
#[unsafe(no_mangle)]
pub extern "C" fn stat_endInit() {
    let cpu = get_process_cpu_time();
    let elapsed = get_high_resolution_time();
    END_INIT_CPU.store(cpu, Ordering::Relaxed);
    END_INIT_ELAPSED.store(elapsed, Ordering::Relaxed);
    let _guard = StatsLock::acquire();
    unsafe {
        STATS.init_cpu_ns = cpu.wrapping_sub(START_INIT_CPU.load(Ordering::Relaxed));
        STATS.init_elapsed_ns = elapsed.wrapping_sub(START_INIT_ELAPSED.load(Ordering::Relaxed));
    }
}

/// Return nanoseconds since the start of RTS initialization.
#[unsafe(no_mangle)]
pub extern "C" fn stat_getElapsedTime() -> i64 {
    get_high_resolution_time().wrapping_sub(START_INIT_ELAPSED.load(Ordering::Relaxed))
}

/// Copy the current RTS statistics and add current process times.
///
/// # Safety
///
/// `out` must point to a writable RTSStats record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getRTSStats(out: *mut RtsStats) {
    let mut snapshot = {
        let _guard = StatsLock::acquire();
        unsafe { STATS }
    };
    let mut times = [0_i64; 4];
    unsafe {
        ghc_rust_stats_times(
            get_process_cpu_time(),
            get_high_resolution_time(),
            END_INIT_CPU.load(Ordering::Relaxed),
            END_INIT_ELAPSED.load(Ordering::Relaxed),
            snapshot.gc_cpu_ns,
            snapshot.gc_elapsed_ns,
            snapshot.nonmoving_gc_cpu_ns,
            times.as_mut_ptr(),
        );
    }
    snapshot.cpu_ns = times[0];
    snapshot.elapsed_ns = times[1];
    snapshot.mutator_cpu_ns = times[2];
    snapshot.mutator_elapsed_ns = times[3];
    unsafe { out.write(snapshot) };
}

/// Add one completed collection to the RTS statistics.
///
/// # Safety
///
/// The caller holds the statistics lock. It supplies valid statistics and
/// generation arrays with an entry at `gen`.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stats_accumulate_gc(
    stats: *mut RtsStats,
    coll_cpu: *mut i64,
    coll_elapsed: *mut i64,
    coll_max_pause: *mut i64,
    generation: u32,
    major_gen: u32,
    tot_alloc_bytes: u64,
    max_mem_bytes: u64,
    any_work: usize,
    scav_find_work: usize,
    max_n_todo_overflow: usize,
) {
    unsafe {
        let s = &mut *stats;
        let gc = s.gc;
        let g = generation as usize;

        s.gcs = s.gcs.wrapping_add(1);
        s.allocated_bytes = tot_alloc_bytes;
        s.max_mem_in_use_bytes = max_mem_bytes;

        let cpu = coll_cpu.add(g);
        cpu.write(cpu.read().wrapping_add(gc.cpu_ns));
        let elapsed = coll_elapsed.add(g);
        elapsed.write(elapsed.read().wrapping_add(gc.elapsed_ns));
        let max_pause = coll_max_pause.add(g);
        max_pause.write(max_pause.read().max(gc.elapsed_ns));

        s.copied_bytes = s.copied_bytes.wrapping_add(gc.copied_bytes);
        if gc.threads > 1 {
            s.par_copied_bytes = s.par_copied_bytes.wrapping_add(gc.copied_bytes);
            s.cumulative_par_max_copied_bytes = s
                .cumulative_par_max_copied_bytes
                .wrapping_add(gc.par_max_copied_bytes);
            s.cumulative_par_balanced_copied_bytes = s
                .cumulative_par_balanced_copied_bytes
                .wrapping_add(gc.par_balanced_copied_bytes);
            s.any_work = s.any_work.wrapping_add(any_work as u64);
            s.scav_find_work = s.scav_find_work.wrapping_add(scav_find_work as u64);
            s.max_n_todo_overflow = s
                .max_n_todo_overflow
                .wrapping_add((max_n_todo_overflow as u64).max(s.max_n_todo_overflow));
        }
        s.gc_cpu_ns = s.gc_cpu_ns.wrapping_add(gc.cpu_ns);
        s.gc_elapsed_ns = s.gc_elapsed_ns.wrapping_add(gc.elapsed_ns);
        s.gc_sync_elapsed_ns = s.gc_sync_elapsed_ns.wrapping_add(gc.sync_elapsed_ns);

        if generation == major_gen {
            s.major_gcs = s.major_gcs.wrapping_add(1);
            s.max_live_bytes = s.max_live_bytes.max(gc.live_bytes);
            s.max_large_objects_bytes = s.max_large_objects_bytes.max(gc.large_objects_bytes);
            s.max_compact_bytes = s.max_compact_bytes.max(gc.compact_bytes);
            s.max_slop_bytes = s.max_slop_bytes.max(gc.slop_bytes);
            s.cumulative_live_bytes = s.cumulative_live_bytes.wrapping_add(gc.live_bytes);
        }
    }
}

/// Calculate derived times from a copied RTS statistics record.
///
/// # Safety
///
/// `out` must point to four writable `i64` values. The outputs are CPU,
/// elapsed, mutator CPU, and mutator elapsed times, in that order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_stats_times(
    current_cpu: i64,
    current_elapsed: i64,
    init_cpu: i64,
    init_elapsed: i64,
    gc_cpu: i64,
    gc_elapsed: i64,
    nonmoving_gc_cpu: i64,
    out: *mut i64,
) {
    let cpu = current_cpu.wrapping_sub(init_cpu);
    let elapsed = current_elapsed.wrapping_sub(init_elapsed);
    unsafe {
        ptr::write(out, cpu);
        ptr::write(out.add(1), elapsed);
        ptr::write(
            out.add(2),
            cpu.wrapping_sub(gc_cpu).wrapping_sub(nonmoving_gc_cpu),
        );
        ptr::write(out.add(3), elapsed.wrapping_sub(gc_elapsed));
    }
}

#[path = "stats_native_impl.rs"]
mod native_impl;
