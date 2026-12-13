use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::size_of;
use core::ptr;

include!(env!("RTS_FLAGS_LAYOUT_RS"));

#[repr(C, align(8))]
struct Flags([u8; FLAGS_SIZE]);

// Hadrian measures FLAGS_SIZE and each field offset for the selected RTS way.
#[unsafe(no_mangle)]
static mut RtsFlags: Flags = Flags([0; FLAGS_SIZE]);

#[repr(C)]
struct Config {
    enabled: c_int,
    padding: c_int,
    suggestions: i64,
    options: *const c_char,
    remaining: [u64; 11],
}

const _: () = assert!(size_of::<Config>() == 112);

unsafe extern "C" {
    static mut rtsConfig: [u64; 14];
    static mut rts_argc: c_int;
    static mut rts_argv: *mut *mut c_char;
    static mut rts_argv_size: c_int;
    fn getPageSize() -> usize;
    fn sysconf(selector: c_int) -> c_long;
    fn getenv(name: *const c_char) -> *mut c_char;
    fn strlen(text: *const c_char) -> usize;
    fn strcmp(left: *const c_char, right: *const c_char) -> c_int;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn setProgArgv(argc: c_int, argv: *const *mut c_char);
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
}

unsafe fn field<T: Copy>(offset: usize, value: T) {
    unsafe {
        debug_assert!(offset + size_of::<T>() <= FLAGS_SIZE);
        ptr::addr_of_mut!(RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .write_unaligned(value);
    }
}

unsafe fn read<T: Copy>(offset: usize) -> T {
    unsafe {
        ptr::addr_of!(RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .read_unaligned()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn initRtsFlagsDefaults() {
    unsafe {
        ptr::write_bytes(ptr::addr_of_mut!(RtsFlags).cast::<u8>(), 0, FLAGS_SIZE);

        let pages = sysconf(SC_PHYS_PAGES as c_int);
        let physical = if pages > 0 {
            (pages as u64).wrapping_mul(getPageSize() as u64)
        } else {
            0
        };
        let stack_bytes = if physical == 0 {
            8 * 1024 * 1024
        } else {
            (physical * 8 / 10).min(u32::MAX as u64 * 8)
        };
        field(GC_MAX_STACK, (stack_bytes / 8) as u32);
        field(GC_INITIAL_STACK, 128_u32);
        field(GC_STACK_CHUNK, 4096_u32);
        field(GC_STACK_BUFFER, 128_u32);
        field(GC_MIN_ALLOC, (4 * 1024 * 1024 / BLOCK_BYTES) as u32);
        field(GC_NURSERY_CHUNK, -1_i32);
        field(GC_MIN_OLD, (1024 * 1024 / BLOCK_BYTES) as u32);
        field(GC_HEAP_LIMIT_GRACE, 1024 * 1024_usize);
        field(GC_PC_FREE, 3.0_f64);
        field(GC_OLD_GEN_FACTOR, 2.0_f64);
        field(GC_RETURN_DECAY, 4.0_f64);
        field(GC_DENSE_ALLOCATORS, 16_u16);
        field(GC_GENERATIONS, 2_u32);
        field(GC_SQUEEZE, true);
        field(GC_COMPACT_THRESHOLD, 30.0_f64);
        field(GC_IDLE_DELAY, 300_000_000_i64);
        field(GC_DO_IDLE, true);
        field(GC_ALLOC_LIMIT_GRACE, (100 * 1024 / BLOCK_BYTES) as usize);
        field(GC_NUMA_MASK, 1_usize);
        field(GC_ADDRESS_SPACE, 1_u64 << 40);
        field(CONC_CONTEXT_TIME, 20_000_000_i64);
        field(
            MISC_TICK_TIME,
            if cfg!(ghc_rts_profiling) {
                1_000_000_i64
            } else {
                10_000_000_i64
            },
        );
        field(MISC_SIGNALS, true);
        field(MISC_SEH, true);
        field(MISC_STACK_TRACE, true);
        field(MISC_IO_WORKERS, 1_u32);
        field(PROF_HEAP_INTERVAL, 100_000_000_i64);
        field(PROF_START_HEAP, true);
        field(PROF_START_TIME, true);
        if cfg!(ghc_rts_profiling) {
            field(PROF_MAX_RETAINERS, 8_u32);
            field(PROF_CCS_LENGTH, 25_u32);
        }
        if cfg!(ghc_rts_threaded) {
            field(PAR_CAPABILITIES, 1_u32);
            field(PAR_MIGRATE, true);
            field(PAR_SPARKS, 4096_u32);
            field(PAR_GC, true);
            field(PAR_BALANCE, true);
            field(PAR_BALANCE_GEN, u32::MAX);
        }
        field(HPC_WRITE, true);
        field(HPC_READ, 1_i32);
    }
}

unsafe fn fail(message: *const c_char, value: *const c_char) -> ! {
    unsafe {
        errorBelch(message, value);
        stg_exit(1)
    }
}

// The first native parser accepts the old-generation size used by Hadrian.
unsafe fn parse_option(option: *const c_char, enabled: c_int) {
    if unsafe { option.read() } != b'-' as c_char
        || unsafe { option.add(1).read() } != b'O' as c_char
    {
        unsafe { fail(c"unsupported Rust RTS option: %s".as_ptr(), option) }
    }
    if enabled != 4 {
        unsafe { fail(c"RTS option is disabled: %s".as_ptr(), option) }
    }
    let mut cursor = unsafe { option.add(2) };
    let mut number = 0_u64;
    while unsafe { cursor.read() } >= b'0' as c_char && unsafe { cursor.read() } <= b'9' as c_char {
        number = match number
            .checked_mul(10)
            .and_then(|n| n.checked_add((unsafe { cursor.read() } as u8 - b'0') as u64))
        {
            Some(n) => n,
            None => unsafe { fail(c"invalid Rust RTS size: %s".as_ptr(), option) },
        };
        cursor = unsafe { cursor.add(1) };
    }
    if cursor == unsafe { option.add(2) } {
        unsafe { fail(c"invalid Rust RTS size: %s".as_ptr(), option) }
    }
    let suffix = unsafe { cursor.read() } as u8;
    if suffix != 0 && unsafe { cursor.add(1).read() } != 0 {
        unsafe { fail(c"invalid Rust RTS size suffix: %s".as_ptr(), option) }
    }
    let multiplier = match suffix {
        0 | b'B' | b'b' => 1_u64,
        b'W' | b'w' => 8,
        b'K' | b'k' => 1 << 10,
        b'M' | b'm' => 1 << 20,
        b'G' | b'g' => 1 << 30,
        b'T' | b't' => 1 << 40,
        _ => unsafe { fail(c"invalid Rust RTS size suffix: %s".as_ptr(), option) },
    };
    let bytes = match number.checked_mul(multiplier) {
        Some(n) if n >= BLOCK_BYTES as u64 && n <= u32::MAX as u64 * BLOCK_BYTES as u64 => n,
        _ => unsafe {
            fail(
                c"Rust RTS size is outside the allowed range: %s".as_ptr(),
                option,
            )
        },
    };
    unsafe { field(GC_MIN_OLD, (bytes / BLOCK_BYTES as u64) as u32) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn setupRtsFlags(argc: *mut c_int, argv: *mut *mut c_char, config: Config) {
    unsafe {
        ptr::copy_nonoverlapping(
            (&raw const config).cast::<u8>(),
            (&raw mut rtsConfig).cast::<u8>(),
            112,
        );
        if !config.options.is_null() || !getenv(c"GHCRTS".as_ptr()).is_null() {
            fail(
                c"Rust RTS does not support configured or GHCRTS options: %s".as_ptr(),
                c"".as_ptr(),
            );
        }
        let original = argc.read();
        if original < 1 || argv.is_null() {
            fail(c"invalid Rust RTS arguments: %s".as_ptr(), c"".as_ptr());
        }
        let args = stgMallocBytes(
            (original as usize + 1) * size_of::<*mut c_char>(),
            c"setupRtsFlags".as_ptr(),
        )
        .cast::<*mut c_char>();
        rts_argv = args;
        rts_argv_size = original + 1;
        rts_argc = 0;
        let mut program = 1_usize;
        let mut in_rts = false;
        let mut all_program = config.enabled == 1 || config.enabled == 2;
        for index in 1..original as usize {
            let arg = argv.add(index).read();
            if !all_program && strcmp(arg, c"--RTS".as_ptr()) == 0 {
                all_program = true;
                in_rts = false;
            } else if !all_program && strcmp(arg, c"--".as_ptr()) == 0 {
                all_program = true;
                argv.add(program).write(arg);
                program += 1;
            } else if !all_program && strcmp(arg, c"+RTS".as_ptr()) == 0 {
                if config.enabled == 0 {
                    fail(c"RTS options are disabled: %s".as_ptr(), arg);
                }
                in_rts = true;
            } else if !all_program && strcmp(arg, c"-RTS".as_ptr()) == 0 {
                in_rts = false;
            } else if in_rts {
                parse_option(arg, config.enabled);
                let length = strlen(arg) + 1;
                let copy =
                    stgMallocBytes(length, c"setupRtsFlags option".as_ptr()).cast::<c_char>();
                ptr::copy_nonoverlapping(arg, copy, length);
                args.add(rts_argc as usize).write(copy);
                rts_argc += 1;
            } else {
                argv.add(program).write(arg);
                program += 1;
            }
        }
        args.add(rts_argc as usize).write(ptr::null_mut());
        argv.add(program).write(ptr::null_mut());
        argc.write(program as c_int);
        setProgArgv(program as c_int, argv);

        // The default nursery chunk size is disabled below the 16 MiB threshold.
        if read::<i32>(GC_NURSERY_CHUNK) == -1 {
            field(GC_NURSERY_CHUNK, 0_i32);
        }
        let tick = read::<i64>(MISC_TICK_TIME);
        if tick > 0 {
            field(
                CONC_CONTEXT_TICKS,
                (read::<i64>(CONC_CONTEXT_TIME).max(0) as u64 / tick as u64) as c_int,
            );
            field(
                PROF_HEAP_TICKS,
                (read::<i64>(PROF_HEAP_INTERVAL).max(0) as u64 / tick as u64) as u32,
            );
        }
        if cfg!(ghc_rts_threaded) {
            field(PAR_BALANCE_GEN, 1_u32);
        }
    }
}

/// Report whether the selected RTS flags request GC statistics.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getRTSStatsEnabled() -> c_int {
    (unsafe { read::<u32>(GC_GIVE_STATS) } != 0) as c_int
}
