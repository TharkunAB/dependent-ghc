#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

include!(env!("STARTUP_NATIVE_LAYOUT_RS"));

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RtsConfig {
    rts_opts_enabled: c_int,
    rts_opts_suggestions: i64,
    rts_opts: *const c_char,
    rts_hs_main: i64,
    keep_cafs: i64,
    eventlog_writer: *const c_void,
    defaults_hook: Option<unsafe extern "C" fn()>,
    on_exit_hook: Option<unsafe extern "C" fn()>,
    stack_overflow_hook: Option<unsafe extern "C" fn(usize)>,
    out_of_heap_hook: Option<unsafe extern "C" fn(usize, usize)>,
    malloc_fail_hook: Option<unsafe extern "C" fn(usize, *const c_char)>,
    gc_done_hook: Option<unsafe extern "C" fn(*const c_void)>,
    long_gc_sync: Option<unsafe extern "C" fn(u32, i64)>,
    long_gc_sync_end: Option<unsafe extern "C" fn(i64)>,
}

const _: () = assert!(core::mem::size_of::<RtsConfig>() == CONFIG_BYTES);
const _: () =
    assert!(core::mem::offset_of!(RtsConfig, rts_opts_enabled) == CONFIG_RTS_OPTIONS_ENABLED);
const _: () = assert!(core::mem::offset_of!(RtsConfig, keep_cafs) == CONFIG_KEEP_CAFS);
const _: () = assert!(core::mem::offset_of!(RtsConfig, defaults_hook) == CONFIG_DEFAULTS_HOOK);
const _: () = assert!(core::mem::offset_of!(RtsConfig, on_exit_hook) == CONFIG_ON_EXIT_HOOK);
const _: () = assert!(MUTEX_BYTES == 40 && MUTEX_ALIGNMENT == 8);

static INIT_COUNT: AtomicIsize = AtomicIsize::new(0);
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    static defaultRtsConfig: RtsConfig;
    static mut rtsConfig: RtsConfig;
    static RtsFlags: u8;
    static mut ghc_hs_iface: *mut u8;
    static mut capabilities: *mut *mut u8;
    static n_capabilities: u32;
    static mut generations: *mut u8;
    static mut nurseries: *mut u8;
    static mut sm_mutex: u8;
    static mut nonmoving_weak_ptr_list: *mut u8;
    #[cfg(ghc_rts_profiling)]
    static mut prof_file: *mut c_void;
    fn errorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
    fn stg_exit(status: c_int) -> !;
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn __errno_location() -> *mut c_int;
    fn fclose(file: *mut c_void) -> c_int;
    fn init_ghc_hs_iface();
    fn initStats0();
    fn stat_startInit();
    fn initRtsFlagsDefaults();
    fn setKeepCAFs();
    fn setFullProgArgv(argc: c_int, argv: *const *mut c_char);
    fn setupRtsFlags(argc: *mut c_int, argv: *mut *mut c_char, config: RtsConfig);
    fn selectIOManager();
    fn setVectorSupport();
    fn initAdjustors();
    fn initLinkerMMap();
    fn initStats1();
    fn initTracing();
    fn postInitEvent(callback: unsafe extern "C" fn());
    fn traceWallClockTime_();
    fn traceOSProcessInfo_();
    fn dumpIPEToEventLog();
    fn flushTrace();
    fn libdwPoolInit();
    fn initTimer();
    fn initScheduler();
    fn initBuiltinClosures();
    fn initStorage();
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    fn nonmovingExit();
    fn initStablePtrTable();
    fn initStableNameTable();
    fn getStablePtr(closure: *mut u8) -> *mut c_void;
    fn processForeignExports();
    fn initTopHandler();
    fn initGlobalStore();
    fn initFileLocking();
    fn initProfiling();
    fn initIpe();
    fn initHeapProfiling();
    fn unpauseTimer();
    fn initUserSignals();
    fn initDefaultHandlers();
    fn startIOManager();
    fn startupHpc();
    fn stat_endInit();
    fn stat_startExit();
    fn rts_lock() -> *mut u8;
    fn rts_evalIO(cap: *mut *mut u8, closure: *mut u8, result: *mut *mut u8);
    fn rts_unlock(cap: *mut u8);
    fn checkFPUStack();
    fn stopIOManager();
    fn exitScheduler(wait_foreign: bool);
    fn runAllCFinalizers(weak: *mut u8);
    fn freeSignalHandlers();
    fn exitTimer();
    fn emitTickyCounterDefs();
    fn resetTerminalSettings();
    fn resetDefaultHandlers();
    fn stat_endExit();
    fn exitHpc();
    fn stat_exitReport();
    fn finishCapEventLogging();
    fn freeScheduler();
    fn exitGlobalStore();
    fn exitLinker();
    fn freeFileLocking();
    fn exitStaticPtrTable();
    fn exitTopHandler();
    fn exitStablePtrTable();
    fn exitStableNameTable();
    fn reportCCSProfiling();
    fn endHeapProfiling();
    fn freeHeapProfiling();
    fn endProfiling();
    fn freeProfiling();
    fn endTracing();
    fn freeTracing();
    fn PrintTickyInfo();
    fn exitIOManager(wait_foreign: bool);
    fn finiUserSignals();
    fn stat_exit();
    fn freeRtsArgs();
    fn freeThreadingResources();
    fn exitIpe();
    fn stgFree(pointer: *mut c_void);
    fn freeAllMBlocks();
    fn freeGcThreads();
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { read((&raw const RtsFlags).cast(), offset) }
}

// Note [Standard file descriptors at startup]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A closed standard descriptor can be reused by an RTS pipe or socket.
// Open /dev/null at that descriptor before any RTS subsystem opens a file.
// Keep the original read/write mode for each standard descriptor.

unsafe fn sanitise_standard_fds() {
    for descriptor in 0..=2 {
        let open_now = unsafe { fcntl(descriptor, F_GETFD_VALUE as c_int) };
        if open_now != -1 || unsafe { __errno_location().read() } != EBADF_VALUE as c_int {
            continue;
        }
        let mode = if descriptor == 0 {
            O_RDONLY_VALUE as c_int
        } else {
            O_WRONLY_VALUE as c_int
        };
        let opened = loop {
            let result = unsafe { open(c"/dev/null".as_ptr(), mode) };
            if result != -1 || unsafe { __errno_location().read() } != EINTR_VALUE as c_int {
                break result;
            }
        };
        if opened == -1 {
            return;
        }
        if opened != descriptor {
            unsafe { close(opened) };
            return;
        }
    }
}

const GC_ROOT_FIELDS: &[usize] = &[
    IFACE_RUN_IO,
    IFACE_RUN_NON_IO,
    IFACE_FLUSH_HANDLES,
    IFACE_RUN_FINALIZERS,
    IFACE_STACK_OVERFLOW,
    IFACE_HEAP_OVERFLOW,
    IFACE_UNPACK_CSTRING,
    IFACE_BLOCKED_MVAR,
    IFACE_NON_TERMINATION,
    IFACE_BLOCKED_STM,
    IFACE_ALLOC_LIMIT,
    IFACE_CANNOT_COMPACT_FUNCTION,
    IFACE_CANNOT_COMPACT_PINNED,
    IFACE_CANNOT_COMPACT_MUTABLE,
    IFACE_NESTED_ATOMICALLY,
    IFACE_UNDERFLOW,
    IFACE_OVERFLOW,
    IFACE_DIV_ZERO,
    IFACE_RUN_SPARKS,
    IFACE_ENSURE_IOMGR,
    IFACE_INTERRUPT_IOMGR,
    IFACE_IOMGR_CAP_CHANGED,
    IFACE_RUN_HANDLERS,
    IFACE_ABSENT_SUM,
    IFACE_ALLOC_HANDLER,
];

unsafe fn init_builtin_gc_roots() {
    unsafe {
        let iface = ghc_hs_iface;
        if iface.is_null() {
            barf(c"RTS/Haskell interface is not initialized".as_ptr());
        }
        for &offset in GC_ROOT_FIELDS {
            getStablePtr(read::<*mut u8>(iface, offset));
        }
    }
}

/// Start the native RTS once for all nested users of hs_init_ghc.
///
/// # Safety
///
/// `argc` and `argv`, when supplied, must point to a writable argument vector.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_init_ghc(
    argc: *mut c_int,
    argv: *mut *mut *mut c_char,
    config: RtsConfig,
) {
    let count = INIT_COUNT.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    if count > 1 {
        return;
    }
    if SHUTDOWN.load(Ordering::Acquire) {
        unsafe {
            errorBelch(c"hs_init_ghc: reinitializing after shutdown is unsupported".as_ptr());
            stg_exit(1);
        }
    }
    unsafe {
        sanitise_standard_fds();
        setlocale(LC_CTYPE_VALUE as c_int, c"".as_ptr());
        init_ghc_hs_iface();
        initStats0();
        stat_startInit();
        initRtsFlagsDefaults();
        let Some(defaults) = config.defaults_hook else {
            barf(c"hs_init_ghc: missing defaults hook".as_ptr());
        };
        defaults();
        if config.keep_cafs != 0 {
            setKeepCAFs();
        }
        if argc.is_null() || argv.is_null() {
            let mut default_count = 1;
            let mut default_args = [c"<unknown>".as_ptr().cast_mut(), null_mut()];
            setFullProgArgv(default_count, default_args.as_ptr());
            setupRtsFlags(&raw mut default_count, default_args.as_mut_ptr(), config);
        } else {
            let args = argv.read();
            setFullProgArgv(argc.read(), args);
            setupRtsFlags(argc, args, config);
        }
        selectIOManager();
        setVectorSupport();
        initAdjustors();
        if LINKER_MMAP_ENABLED != 0 {
            initLinkerMMap();
        }
        initStats1();
        if TRACING_ENABLED != 0 {
            initTracing();
        }
        libdwPoolInit();
        initTimer();
        initScheduler();
        if TRACING_ENABLED != 0 {
            postInitEvent(traceWallClockTime_);
            postInitEvent(traceOSProcessInfo_);
            flushTrace();
        }
        initBuiltinClosures();
        initStorage();
        initStablePtrTable();
        initStableNameTable();
        init_builtin_gc_roots();
        processForeignExports();
        initTopHandler();
        initGlobalStore();
        initFileLocking();
        if PROFILING_ENABLED != 0 {
            initProfiling();
        }
        initIpe();
        if TRACING_ENABLED != 0 {
            postInitEvent(dumpIPEToEventLog);
        }
        initHeapProfiling();
        unpauseTimer();
        if USER_SIGNALS_ENABLED != 0 && flag::<bool>(FLAGS_INSTALL_SIGNALS) {
            initUserSignals();
            initDefaultHandlers();
        }
        startIOManager();
        startupHpc();
        stat_endInit();
    }
}

/// Start the RTS with its default configuration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_init(argc: *mut c_int, argv: *mut *mut *mut c_char) {
    unsafe { hs_init_ghc(argc, argv, defaultRtsConfig) }
}

/// Start the RTS with all command-line RTS options enabled.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_init_with_rtsopts(argc: *mut c_int, argv: *mut *mut *mut c_char) {
    unsafe {
        let mut config = defaultRtsConfig;
        config.rts_opts_enabled = RTS_OPTIONS_ALL_VALUE as c_int;
        hs_init_ghc(argc, argv, config);
    }
}

/// Start Haskell through the compatibility entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn startupHaskell(
    mut argc: c_int,
    mut argv: *mut *mut c_char,
    _init_root: Option<unsafe extern "C" fn()>,
) {
    unsafe { hs_init(&raw mut argc, &raw mut argv) }
}

/// Account for each capability's active nursery and allocation block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateNurseriesStats() {
    unsafe {
        for index in 0..n_capabilities {
            let cap = capabilities.add(index as usize).read();
            for offset in [CAP_CURRENT_NURSERY, CAP_CURRENT_ALLOC] {
                let descriptor = read::<*mut u8>(cap, offset);
                if !descriptor.is_null() {
                    let start = read::<*mut u8>(descriptor, BD_START);
                    let free = read::<*mut u8>(descriptor, BD_FREE);
                    let used = (free.addr() - start.addr()) / core::mem::size_of::<usize>();
                    let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
                    cap.add(CAP_TOTAL_ALLOCATED)
                        .cast::<u64>()
                        .write(total.wrapping_add(used as u64));
                }
            }
        }
    }
}

/// Finish storage accounting and report the final storage statistics.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitStorage() {
    unsafe {
        if flag::<bool>(FLAGS_USE_NONMOVING) {
            #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
            nonmovingExit();
            #[cfg(not(all(ghc_rts_threaded, not(ghc_rts_profiling))))]
            barf(c"native storage shutdown: this RTS way does not support non-moving GC".as_ptr());
        }
        updateNurseriesStats();
        stat_exitReport();
    }
}

/// Release storage metadata after foreign calls have stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeStorage(free_heap: bool) {
    unsafe {
        stgFree(generations.cast());
        if free_heap {
            freeAllMBlocks();
        }
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_destroy((&raw mut sm_mutex).cast()) != 0 {
            barf(c"native storage mutex shutdown failed".as_ptr());
        }
        stgFree(nurseries.cast());
        freeGcThreads();
    }
}

unsafe fn flush_std_handles() {
    unsafe {
        let mut cap = rts_lock();
        let closure = read::<*mut u8>(ghc_hs_iface, IFACE_FLUSH_HANDLES);
        rts_evalIO(&raw mut cap, closure, null_mut());
        rts_unlock(cap);
    }
}

/// Shut down the RTS after its last hs_init_ghc owner exits.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_exit_(wait_foreign: bool) {
    let count = INIT_COUNT.fetch_sub(1, Ordering::SeqCst).wrapping_sub(1);
    if count > 0 {
        return;
    }
    if count < 0 {
        unsafe { errorBelch(c"warning: too many hs_exit()s".as_ptr()) };
        return;
    }
    SHUTDOWN.store(true, Ordering::Release);
    unsafe {
        stat_startExit();
        let Some(on_exit) = rtsConfig.on_exit_hook else {
            barf(c"hs_exit_: missing on-exit hook".as_ptr());
        };
        on_exit();
        flush_std_handles();
        if DEBUG_ENABLED != 0 {
            checkFPUStack();
        }
        stopIOManager();
        exitScheduler(wait_foreign);
        for index in 0..n_capabilities {
            let cap = capabilities.add(index as usize).read();
            runAllCFinalizers(read::<*mut u8>(cap, CAP_WEAK_PTR_LIST_HD));
        }
        for index in 0..flag::<u32>(FLAGS_GENERATIONS) as usize {
            runAllCFinalizers(read::<*mut u8>(
                generations.add(index * GEN_BYTES),
                GEN_WEAK_PTR_LIST,
            ));
        }
        runAllCFinalizers(nonmoving_weak_ptr_list);
        let signals = USER_SIGNALS_ENABLED != 0 && flag::<bool>(FLAGS_INSTALL_SIGNALS);
        if signals {
            freeSignalHandlers();
        }
        exitTimer();
        if TICKY_ENABLED != 0 && TRACING_ENABLED != 0 && flag::<bool>(FLAGS_TRACE_TICKY) {
            emitTickyCounterDefs();
        }
        resetTerminalSettings();
        if signals {
            resetDefaultHandlers();
        }
        stat_endExit();
        exitHpc();
        exitStorage();
        if TRACING_ENABLED != 0 {
            finishCapEventLogging();
        }
        freeScheduler();
        exitGlobalStore();
        exitLinker();
        freeFileLocking();
        exitStaticPtrTable();
        exitTopHandler();
        exitStablePtrTable();
        exitStableNameTable();
        if PROFILING_ENABLED != 0 {
            reportCCSProfiling();
        }
        endHeapProfiling();
        freeHeapProfiling();
        if PROFILING_ENABLED != 0 {
            endProfiling();
            freeProfiling();
        }
        #[cfg(ghc_rts_profiling)]
        if !prof_file.is_null() {
            fclose(prof_file);
        }
        if TRACING_ENABLED != 0 {
            endTracing();
            freeTracing();
        }
        if TICKY_ENABLED != 0 {
            if flag::<bool>(FLAGS_SHOW_TICKY) {
                PrintTickyInfo();
            }
            let file = flag::<*mut c_void>(FLAGS_TICKY_FILE);
            if !file.is_null() {
                fclose(file);
            }
        }
        exitIOManager(wait_foreign);
        if signals {
            finiUserSignals();
        }
        stat_exit();
        freeStorage(wait_foreign);
        freeRtsArgs();
        freeThreadingResources();
        exitIpe();
    }
}

/// Shut down the RTS after foreign calls have completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_exit() {
    unsafe { hs_exit_(true) }
}

/// Shut down the RTS without waiting for foreign calls.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_exit_nowait() {
    unsafe { hs_exit_(false) }
}

/// Shut down through the compatibility entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shutdownHaskell() {
    unsafe { hs_exit() }
}
