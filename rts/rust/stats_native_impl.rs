use super::*;
use core::ffi::{c_char, c_int, c_long, c_void};
use core::sync::atomic::{AtomicI64, Ordering};

include!(env!("STATS_NATIVE_LAYOUT_RS"));

const WORD_BYTES: u64 = size_of::<usize>() as u64;

static GC_CPU_ACC: AtomicI64 = AtomicI64::new(0);
static SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static START_EXIT_CPU: AtomicI64 = AtomicI64::new(0);
static START_EXIT_ELAPSED: AtomicI64 = AtomicI64::new(0);
static START_EXIT_GC_CPU: AtomicI64 = AtomicI64::new(0);
static START_EXIT_GC_ELAPSED: AtomicI64 = AtomicI64::new(0);
static END_EXIT_CPU: AtomicI64 = AtomicI64::new(0);
static END_EXIT_ELAPSED: AtomicI64 = AtomicI64::new(0);

static mut GC_COLL_CPU: *mut i64 = ptr::null_mut();
static mut GC_COLL_ELAPSED: *mut i64 = ptr::null_mut();
static mut GC_COLL_MAX_PAUSE: *mut i64 = ptr::null_mut();
static mut GC_COLL_COUNT: u32 = 0;

unsafe extern "C" {
    static RtsFlags: u8;
    static rtsConfig: u8;
    static capabilities: *mut *mut u8;
    static n_capabilities: u32;
    static generations: *mut u8;
    static mblocks_allocated: usize;
    static peak_mblocks_allocated: usize;
    static n_alloc_blocks: usize;
    static mut stderr: *mut c_void;
    fn stgCallocBytes(count: usize, bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn getCurrentThreadCPUTime() -> i64;
    fn getPageFaults() -> c_long;
    fn updateNurseriesStats();
    fn fprintf(file: *mut c_void, format: *const c_char, ...) -> c_int;
    fn fflush(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn write(fd: c_int, buffer: *const c_void, bytes: usize) -> isize;
    fn barf(format: *const c_char, ...) -> !;
}

unsafe fn field<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read_unaligned() }
}

unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { field(&raw const RtsFlags, offset) }
}

unsafe fn hook() -> Option<unsafe extern "C" fn(*const GcDetails)> {
    unsafe { field(&raw const rtsConfig, CONFIG_GC_DONE_HOOK) }
}

unsafe fn stats_enabled() -> bool {
    unsafe { flag::<u32>(FLAGS_GIVE_STATS) != NO_GC_STATS_VALUE as u32 || hook().is_some() }
}

unsafe fn record_times() -> bool {
    unsafe { stats_enabled() || flag::<u32>(FLAGS_HEAP_PROFILE) != 0 }
}

unsafe fn output_file() -> *mut c_void {
    unsafe {
        let configured = flag::<*mut c_void>(FLAGS_STATS_FILE);
        if configured.is_null() {
            stderr
        } else {
            configured
        }
    }
}

unsafe fn reset_generation_stats() {
    unsafe {
        let count = GC_COLL_COUNT as usize;
        if !GC_COLL_CPU.is_null() {
            ptr::write_bytes(GC_COLL_CPU, 0, count);
            ptr::write_bytes(GC_COLL_ELAPSED, 0, count);
            ptr::write_bytes(GC_COLL_MAX_PAUSE, 0, count);
        }
    }
}

/// Allocate one timing slot for each configured generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initStats1() {
    unsafe {
        let count = flag::<u32>(FLAGS_GENERATIONS);
        if count == 0 {
            barf(c"statistics require at least one generation".as_ptr());
        }
        for array in [
            &raw mut GC_COLL_CPU,
            &raw mut GC_COLL_ELAPSED,
            &raw mut GC_COLL_MAX_PAUSE,
        ] {
            if !(*array).is_null() {
                stgFree((*array).cast());
            }
            *array = stgCallocBytes(count as usize, size_of::<i64>(), c"GC times".as_ptr())
                .cast::<i64>();
            if (*array).is_null() {
                barf(c"GC statistics allocation failed".as_ptr());
            }
        }
        GC_COLL_COUNT = count;
        GC_CPU_ACC.store(0, Ordering::Relaxed);
        SYNC_PENDING.store(false, Ordering::Relaxed);
        if flag::<u32>(FLAGS_GIVE_STATS) >= VERBOSE_GC_STATS_VALUE as u32 {
            fprintf(
                output_file(),
                c"    Alloc    Copied     Live     GC user    GC elap  Gen\n".as_ptr(),
            );
        }
    }
}

/// Reset per-generation timing after a fork.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initGenerationStats() {
    unsafe { reset_generation_stats() }
}

/// Reset child-process statistics and keep the allocated timing arrays.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resetChildProcessStats() {
    STATS_LOCK.store(false, Ordering::Relaxed);
    unsafe { initStats0() };
    GC_CPU_ACC.store(0, Ordering::Relaxed);
    SYNC_PENDING.store(false, Ordering::Relaxed);
    unsafe { reset_generation_stats() };
}

/// Sum the words allocated by every live capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn calcTotalAllocated() -> u64 {
    let mut total = 0_u64;
    unsafe {
        for index in 0..n_capabilities as usize {
            let cap = capabilities.add(index).read();
            total = total.wrapping_add(field::<u64>(cap, CAP_TOTAL_ALLOCATED));
        }
    }
    total
}

unsafe fn generation_words(offset: usize) -> u64 {
    let mut total = 0_u64;
    unsafe {
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        for index in 0..count {
            let generation = generations.add(index * GENERATION_BYTES);
            total = total.wrapping_add(field::<usize>(generation, offset) as u64);
        }
    }
    total
}

/// Return the allocation total at the last completed collection.
#[unsafe(no_mangle)]
pub extern "C" fn getAllocations() -> u64 {
    let _guard = StatsLock::acquire();
    unsafe { STATS.allocated_bytes }
}

/// Save the start of RTS shutdown and its current GC totals.
#[unsafe(no_mangle)]
pub extern "C" fn stat_startExit() {
    let _guard = StatsLock::acquire();
    START_EXIT_CPU.store(get_process_cpu_time(), Ordering::Relaxed);
    START_EXIT_ELAPSED.store(get_high_resolution_time(), Ordering::Relaxed);
    unsafe {
        START_EXIT_GC_CPU.store(STATS.gc_cpu_ns, Ordering::Relaxed);
        START_EXIT_GC_ELAPSED.store(STATS.gc_elapsed_ns, Ordering::Relaxed);
    }
}

/// Save the end of RTS shutdown before final statistics reporting.
#[unsafe(no_mangle)]
pub extern "C" fn stat_endExit() {
    let _guard = StatsLock::acquire();
    END_EXIT_CPU.store(get_process_cpu_time(), Ordering::Relaxed);
    END_EXIT_ELAPSED.store(get_high_resolution_time(), Ordering::Relaxed);
}

/// Save the start of the GC synchronization interval.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stat_startGCSync(gct: *mut u8) {
    unsafe {
        gct.add(GCT_GC_SYNC_START_ELAPSED)
            .cast::<i64>()
            .write_unaligned(get_high_resolution_time());
        SYNC_PENDING.store(true, Ordering::Release);
    }
}

/// Save the current worker's CPU clock if GC timing is enabled.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stat_startGCWorker(_cap: *mut u8, gct: *mut u8) {
    unsafe {
        if record_times() {
            gct.add(GCT_GC_START_CPU)
                .cast::<i64>()
                .write_unaligned(getCurrentThreadCPUTime());
        }
    }
}

/// Add one completed worker's CPU time to the current collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stat_endGCWorker(_cap: *mut u8, gct: *mut u8) {
    unsafe {
        if record_times() {
            let start = field::<i64>(gct, GCT_GC_START_CPU);
            let delta = getCurrentThreadCPUTime().saturating_sub(start);
            GC_CPU_ACC.fetch_add(delta, Ordering::Relaxed);
        }
    }
}

/// Start collection timing and account for the active nursery blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stat_startGC(cap: *mut u8, gct: *mut u8) {
    unsafe {
        if flag::<bool>(FLAGS_RING_BELL) {
            let bell = b"\x07";
            write(2, bell.as_ptr().cast(), 1);
        }
        GC_CPU_ACC.store(0, Ordering::Relaxed);
        stat_startGCWorker(cap, gct);
        let elapsed = get_high_resolution_time();
        gct.add(GCT_GC_START_ELAPSED)
            .cast::<i64>()
            .write_unaligned(elapsed);
        if !cfg!(ghc_rts_threaded) || !SYNC_PENDING.swap(false, Ordering::AcqRel) {
            gct.add(GCT_GC_SYNC_START_ELAPSED)
                .cast::<i64>()
                .write_unaligned(elapsed);
        }
        if flag::<u32>(FLAGS_GIVE_STATS) != NO_GC_STATS_VALUE as u32 {
            gct.add(GCT_GC_START_FAULTS)
                .cast::<usize>()
                .write_unaligned(getPageFaults() as usize);
        }
        updateNurseriesStats();
    }
}

/// Fold a completed collection into the public RTS statistics record.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn stat_endGC(
    _cap: *mut u8,
    gct: *mut u8,
    live: usize,
    copied: usize,
    slop: usize,
    generation: u32,
    threads: u32,
    par_max_copied: usize,
    par_balanced_copied: usize,
    any_work: usize,
    scav_find_work: usize,
    max_n_todo_overflow: usize,
) {
    unsafe {
        let _guard = StatsLock::acquire();
        if generation >= GC_COLL_COUNT {
            barf(c"GC statistics generation is out of range".as_ptr());
        }
        let total_alloc = calcTotalAllocated().wrapping_mul(WORD_BYTES);
        STATS.gc.generation = generation;
        STATS.gc.threads = threads;
        STATS.gc.allocated_bytes = total_alloc.wrapping_sub(STATS.allocated_bytes);
        STATS.gc.live_bytes = (live as u64).wrapping_mul(WORD_BYTES);
        STATS.gc.large_objects_bytes = generation_words(GEN_LARGE_WORDS).wrapping_mul(WORD_BYTES);
        STATS.gc.compact_bytes =
            generation_words(GEN_COMPACT_BLOCKS).wrapping_mul(BLOCK_BYTES as u64);
        STATS.gc.slop_bytes = (slop as u64).wrapping_mul(WORD_BYTES);
        STATS.gc.mem_in_use_bytes = (mblocks_allocated as u64).wrapping_mul(MBLOCK_BYTES as u64);
        STATS.gc.copied_bytes = (copied as u64).wrapping_mul(WORD_BYTES);
        STATS.gc.par_max_copied_bytes = (par_max_copied as u64).wrapping_mul(WORD_BYTES);
        STATS.gc.par_balanced_copied_bytes = (par_balanced_copied as u64).wrapping_mul(WORD_BYTES);
        STATS.gc.block_fragmentation_bytes = (mblocks_allocated
            .wrapping_mul(BLOCKS_PER_MBLOCK)
            .wrapping_sub(n_alloc_blocks) as u64)
            .wrapping_mul(BLOCK_BYTES as u64);
        STATS.gc.sync_elapsed_ns = 0;
        STATS.gc.elapsed_ns = 0;
        STATS.gc.cpu_ns = 0;
        if record_times() {
            let now_cpu = get_process_cpu_time();
            let now_elapsed = get_high_resolution_time();
            STATS.cpu_ns = now_cpu.wrapping_sub(START_INIT_CPU.load(Ordering::Relaxed));
            STATS.elapsed_ns = now_elapsed.wrapping_sub(START_INIT_ELAPSED.load(Ordering::Relaxed));
            STATS.gc.sync_elapsed_ns = field::<i64>(gct, GCT_GC_START_ELAPSED)
                .wrapping_sub(field::<i64>(gct, GCT_GC_SYNC_START_ELAPSED));
            STATS.gc.elapsed_ns = now_elapsed.wrapping_sub(field::<i64>(gct, GCT_GC_START_ELAPSED));
            STATS.gc.cpu_ns = GC_CPU_ACC.swap(0, Ordering::Relaxed);
        }
        ghc_rust_stats_accumulate_gc(
            &raw mut STATS,
            GC_COLL_CPU,
            GC_COLL_ELAPSED,
            GC_COLL_MAX_PAUSE,
            generation,
            GC_COLL_COUNT - 1,
            total_alloc,
            (peak_mblocks_allocated as u64).wrapping_mul(MBLOCK_BYTES as u64),
            any_work,
            scav_find_work,
            max_n_todo_overflow,
        );
        if flag::<u32>(FLAGS_GIVE_STATS) >= VERBOSE_GC_STATS_VALUE as u32 {
            fprintf(
                output_file(),
                c"%9llu %9llu %9llu %7.3f %7.3f  (Gen: %u)\n".as_ptr(),
                STATS.gc.allocated_bytes,
                STATS.gc.copied_bytes,
                STATS.gc.live_bytes,
                STATS.gc.cpu_ns as f64 / 1e9,
                STATS.gc.elapsed_ns as f64 / 1e9,
                generation,
            );
        }
        if let Some(done) = hook() {
            done(&raw const STATS.gc);
        }
    }
}

/// Report final allocation, collection, and time totals.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stat_exitReport() {
    unsafe {
        let _guard = StatsLock::acquire();
        let total_alloc = calcTotalAllocated().wrapping_mul(WORD_BYTES);
        STATS.gc.allocated_bytes = total_alloc.wrapping_sub(STATS.allocated_bytes);
        STATS.allocated_bytes = total_alloc;
        let end_elapsed = END_EXIT_ELAPSED.load(Ordering::Relaxed);
        let start_cpu = START_EXIT_CPU.load(Ordering::Relaxed);
        let start_elapsed = START_EXIT_ELAPSED.load(Ordering::Relaxed);
        let exit_gc_cpu = STATS
            .gc_cpu_ns
            .wrapping_sub(START_EXIT_GC_CPU.load(Ordering::Relaxed));
        let exit_gc_elapsed = STATS
            .gc_elapsed_ns
            .wrapping_sub(START_EXIT_GC_ELAPSED.load(Ordering::Relaxed));
        STATS.cpu_ns = get_process_cpu_time().wrapping_sub(START_INIT_CPU.load(Ordering::Relaxed));
        STATS.elapsed_ns =
            get_high_resolution_time().wrapping_sub(START_INIT_ELAPSED.load(Ordering::Relaxed));
        STATS.mutator_cpu_ns = start_cpu
            .wrapping_sub(END_INIT_CPU.load(Ordering::Relaxed))
            .wrapping_sub(STATS.gc_cpu_ns.wrapping_sub(exit_gc_cpu))
            .wrapping_sub(STATS.nonmoving_gc_cpu_ns)
            .max(0);
        STATS.mutator_elapsed_ns = start_elapsed
            .wrapping_sub(END_INIT_ELAPSED.load(Ordering::Relaxed))
            .wrapping_sub(STATS.gc_elapsed_ns.wrapping_sub(exit_gc_elapsed))
            .max(0);
        let exit_cpu = END_EXIT_CPU
            .load(Ordering::Relaxed)
            .wrapping_sub(start_cpu)
            .wrapping_sub(exit_gc_cpu)
            .max(0);
        let exit_elapsed = end_elapsed
            .wrapping_sub(start_elapsed)
            .wrapping_sub(exit_gc_elapsed)
            .max(0);
        let report = flag::<u32>(FLAGS_GIVE_STATS);
        if report > COLLECT_GC_STATS_VALUE as u32 {
            let file = output_file();
            fprintf(
                file,
                c"%llu bytes allocated in the heap\n".as_ptr(),
                STATS.allocated_bytes,
            );
            fprintf(
                file,
                c"%u GCs, %u major GCs\n".as_ptr(),
                STATS.gcs,
                STATS.major_gcs,
            );
            fprintf(
                file,
                c"%llu bytes maximum residency\n".as_ptr(),
                STATS.max_live_bytes,
            );
            fprintf(
                file,
                c"%llu bytes copied during GC\n".as_ptr(),
                STATS.copied_bytes,
            );
            fprintf(
                file,
                c"%llu bytes maximum memory in use\n".as_ptr(),
                STATS.max_mem_in_use_bytes,
            );
            fprintf(
                file,
                c"CPU: INIT %.3f, MUT %.3f, GC %.3f, EXIT %.3f s\n".as_ptr(),
                STATS.init_cpu_ns as f64 / 1e9,
                STATS.mutator_cpu_ns as f64 / 1e9,
                STATS.gc_cpu_ns as f64 / 1e9,
                exit_cpu as f64 / 1e9,
            );
            fprintf(
                file,
                c"Elapsed: INIT %.3f, MUT %.3f, GC %.3f, EXIT %.3f s\n".as_ptr(),
                STATS.init_elapsed_ns as f64 / 1e9,
                STATS.mutator_elapsed_ns as f64 / 1e9,
                STATS.gc_elapsed_ns as f64 / 1e9,
                exit_elapsed as f64 / 1e9,
            );
            fflush(file);
        }
        let configured = flag::<*mut c_void>(FLAGS_STATS_FILE);
        if report != NO_GC_STATS_VALUE as u32 && !configured.is_null() {
            fflush(configured);
            fclose(configured);
        }
        for array in [
            &raw mut GC_COLL_CPU,
            &raw mut GC_COLL_ELAPSED,
            &raw mut GC_COLL_MAX_PAUSE,
        ] {
            if !(*array).is_null() {
                stgFree((*array).cast());
                *array = ptr::null_mut();
            }
        }
        GC_COLL_COUNT = 0;
    }
}

/// Finish statistics after the final report.
#[unsafe(no_mangle)]
pub extern "C" fn stat_exit() {
    // The statistics lock is an atomic value and owns no OS resource.
}
