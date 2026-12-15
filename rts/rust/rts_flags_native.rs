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
    fn strncmp(left: *const c_char, right: *const c_char, count: usize) -> c_int;
    fn strtod(text: *const c_char, end: *mut *mut c_char) -> f64;
    fn strtol(text: *const c_char, end: *mut *mut c_char, base: c_int) -> c_long;
    fn getNumberOfProcessors() -> u32;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn setProgArgv(argc: c_int, argv: *const *mut c_char);
    fn printRtsInfo(config: Config);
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

unsafe fn size_option(
    option: *const c_char,
    offset: usize,
    minimum: u64,
    maximum: u64,
    zero: bool,
) -> u64 {
    unsafe {
        let text = option.add(offset);
        let mut end = ptr::null_mut();
        let number = strtod(text, &raw mut end);
        if end == text.cast_mut() || !number.is_finite() || number < 0.0 {
            fail(c"invalid Rust RTS size: %s".as_ptr(), option);
        }
        let multiplier = match end.read() as u8 {
            0 | b'B' | b'b' => 1_u64,
            b'W' | b'w' => 8,
            b'K' | b'k' => 1 << 10,
            b'M' | b'm' => 1 << 20,
            b'G' | b'g' => 1 << 30,
            b'T' | b't' => 1 << 40,
            _ => fail(c"invalid Rust RTS size suffix: %s".as_ptr(), option),
        };
        if end.read() != 0 && end.add(1).read() != 0 {
            fail(c"invalid Rust RTS size suffix: %s".as_ptr(), option);
        }
        let scaled = number * multiplier as f64;
        if !scaled.is_finite() || scaled >= u64::MAX as f64 || scaled > maximum as f64 {
            fail(
                c"Rust RTS size is outside the allowed range: %s".as_ptr(),
                option,
            );
        }
        let value = scaled as u64;
        if value < minimum && !(zero && scaled == 0.0) {
            fail(
                c"Rust RTS size is outside the allowed range: %s".as_ptr(),
                option,
            );
        }
        value
    }
}

unsafe fn seconds_option(option: *const c_char, start: usize) -> i64 {
    unsafe {
        let text = option.add(start);
        let mut end = ptr::null_mut();
        let seconds = strtod(text, &raw mut end);
        if end == text.cast_mut()
            || end.read() != 0
            || !seconds.is_finite()
            || seconds < 0.0
            || seconds > i64::MAX as f64 / 1_000_000_000.0
        {
            fail(c"invalid Rust RTS time: %s".as_ptr(), option);
        }
        (seconds * 1_000_000_000.0) as i64
    }
}

unsafe fn parse_option(option: *const c_char, enabled: c_int) {
    unsafe {
        if option.read() != b'-' as c_char {
            fail(c"unsupported Rust RTS option: %s".as_ptr(), option);
        }
        let kind = option.add(1).read() as u8;
        let info = strcmp(option, c"--info".as_ptr()) == 0;
        let auto_io = strcmp(option, c"--io-manager=auto".as_ptr()) == 0;
        let safe = info
            || kind == b'T'
            || kind == b'N'
            || (kind == b'x'
                && option.add(2).read() == b'n' as c_char
                && option.add(3).read() == 0);
        if !safe && enabled != 4 {
            fail(c"RTS option is disabled: %s".as_ptr(), option);
        }
        if safe && enabled != 3 && enabled != 4 {
            fail(c"RTS option is disabled: %s".as_ptr(), option);
        }
        if info {
            printRtsInfo((&raw const rtsConfig).cast::<Config>().read());
            stg_exit(0);
        }
        if auto_io {
            return;
        }
        match kind {
            b'A' => {
                if option.add(2).read() == b'L' as c_char {
                    field(
                        GC_LARGE_ALLOC_LIM,
                        (size_option(
                            option,
                            3,
                            2 * BLOCK_BYTES as u64,
                            u32::MAX as u64 * BLOCK_BYTES as u64,
                            true,
                        ) / BLOCK_BYTES as u64) as u32,
                    );
                } else {
                    field(
                        GC_MIN_ALLOC,
                        (size_option(
                            option,
                            2,
                            2 * BLOCK_BYTES as u64,
                            u32::MAX as u64 * BLOCK_BYTES as u64,
                            false,
                        ) / BLOCK_BYTES as u64) as u32,
                    );
                }
            }
            b'G' => field(
                GC_GENERATIONS,
                size_option(option, 2, 1, GC_MAX_GENERATIONS_VALUE as u64, false) as u32,
            ),
            b'O' => field(
                GC_MIN_OLD,
                (size_option(
                    option,
                    2,
                    BLOCK_BYTES as u64,
                    u32::MAX as u64 * BLOCK_BYTES as u64,
                    false,
                ) / BLOCK_BYTES as u64) as u32,
            ),
            b'K' => {
                let bytes = if option.add(2).read() == 0 {
                    0
                } else {
                    size_option(option, 2, 8, u32::MAX as u64 * 8, true)
                };
                field(GC_MAX_STACK, (bytes / 8) as u32);
            }
            b'k' => {
                let (offset, field_offset) = match option.add(2).read() as u8 {
                    b'c' => (3, GC_STACK_CHUNK),
                    b'b' => (3, GC_STACK_BUFFER),
                    b'i' => (3, GC_INITIAL_STACK),
                    _ => (2, GC_INITIAL_STACK),
                };
                field(
                    field_offset,
                    (size_option(option, offset, 8, u32::MAX as u64 * 8, false) / 8) as u32,
                );
            }
            b'M' => {
                if strncmp(option.add(2), c"grace=".as_ptr(), 6) == 0 {
                    field(
                        GC_HEAP_LIMIT_GRACE,
                        size_option(option, 8, BLOCK_BYTES as u64, usize::MAX as u64, false)
                            as usize,
                    );
                } else {
                    field(
                        GC_MAX_HEAP,
                        (size_option(
                            option,
                            2,
                            BLOCK_BYTES as u64,
                            u32::MAX as u64 * BLOCK_BYTES as u64,
                            true,
                        ) / BLOCK_BYTES as u64) as u32,
                    );
                }
            }
            b'H' => {
                if option.add(2).read() == 0 {
                    field(GC_HEAP_SUGGESTION_AUTO, true);
                } else {
                    let blocks = size_option(
                        option,
                        2,
                        BLOCK_BYTES as u64,
                        u32::MAX as u64 * BLOCK_BYTES as u64,
                        true,
                    ) / BLOCK_BYTES as u64;
                    field(GC_HEAP_SUGGESTION, blocks as u32);
                    field(GC_HEAP_SUGGESTION_AUTO, false);
                }
            }
            b'n' => field(
                GC_NURSERY_CHUNK,
                (size_option(
                    option,
                    2,
                    2 * BLOCK_BYTES as u64,
                    i32::MAX as u64 * BLOCK_BYTES as u64,
                    true,
                ) / BLOCK_BYTES as u64) as i32,
            ),
            b'V' => field(
                MISC_TICK_TIME,
                if option.add(2).read() == 0 {
                    0_i64
                } else {
                    seconds_option(option, 2)
                },
            ),
            b'I' => {
                let suffix = option.add(2).read() as u8;
                if suffix == b'w' {
                    if option.add(3).read() != 0 {
                        field(GC_INTER_IDLE_WAIT, seconds_option(option, 3));
                    }
                } else if suffix != 0 {
                    let delay = seconds_option(option, 2);
                    field(GC_DO_IDLE, delay != 0);
                    if delay != 0 {
                        field(GC_IDLE_DELAY, delay);
                    }
                }
            }
            b'C' => field(
                CONC_CONTEXT_TIME,
                if option.add(2).read() == 0 {
                    0_i64
                } else {
                    seconds_option(option, 2)
                },
            ),
            b'N' => {
                if !cfg!(ghc_rts_threaded) {
                    fail(c"the flag %s requires -threaded".as_ptr(), option);
                }
                let count = if option.add(2).read() == 0 {
                    getNumberOfProcessors()
                } else {
                    let mut end = ptr::null_mut();
                    let parsed = strtol(option.add(2), &raw mut end, 10);
                    if end == option.add(2).cast_mut()
                        || end.read() != 0
                        || parsed <= 0
                        || parsed > c_int::MAX as c_long
                    {
                        fail(c"bad value for %s".as_ptr(), option);
                    }
                    parsed as u32
                };
                if enabled == 3 && count > getNumberOfProcessors() {
                    fail(c"RTS option is disabled: %s".as_ptr(), option);
                }
                field(PAR_CAPABILITIES, count);
            }
            b'T' if option.add(2).read() == 0 => field(GC_GIVE_STATS, 1_u32),
            b'x' => match option.add(2).read() as u8 {
                b'n' if option.add(3).read() == 0 => field(GC_USE_NONMOVING, true),
                b'q' => field(
                    GC_ALLOC_LIMIT_GRACE,
                    (size_option(option, 3, BLOCK_BYTES as u64, isize::MAX as u64, false)
                        / BLOCK_BYTES as u64) as usize,
                ),
                b'r' => field(
                    GC_ADDRESS_SPACE,
                    size_option(option, 3, MBLOCK_BYTES as u64, u64::MAX, false),
                ),
                _ => fail(c"unsupported Rust RTS option: %s".as_ptr(), option),
            },
            _ => fail(c"unsupported Rust RTS option: %s".as_ptr(), option),
        }
    }
}

#[inline]
fn option_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

unsafe fn option_count(mut text: *const c_char) -> usize {
    unsafe {
        if text.is_null() {
            return 0;
        }
        let mut count = 0usize;
        loop {
            while option_space(text.read() as u8) {
                text = text.add(1);
            }
            if text.read() == 0 {
                return count;
            }
            count = count
                .checked_add(1)
                .unwrap_or_else(|| fail(c"too many Rust RTS options: %s".as_ptr(), text));
            while text.read() != 0 && !option_space(text.read() as u8) {
                text = text.add(1);
            }
        }
    }
}

unsafe fn append_options(
    mut text: *const c_char,
    enabled: c_int,
    args: *mut *mut c_char,
    capacity: usize,
) {
    unsafe {
        if text.is_null() {
            return;
        }
        loop {
            while option_space(text.read() as u8) {
                text = text.add(1);
            }
            if text.read() == 0 {
                return;
            }
            let start = text;
            while text.read() != 0 && !option_space(text.read() as u8) {
                text = text.add(1);
            }
            let length = text.offset_from(start) as usize;
            let copy =
                stgMallocBytes(length + 1, c"setupRtsFlags option".as_ptr()).cast::<c_char>();
            ptr::copy_nonoverlapping(start, copy, length);
            copy.add(length).write(0);
            parse_option(copy, enabled);
            if rts_argc < 0 || rts_argc as usize >= capacity - 1 {
                fail(c"too many Rust RTS options: %s".as_ptr(), copy);
            }
            args.add(rts_argc as usize).write(copy);
            rts_argc += 1;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn setupRtsFlags(argc: *mut c_int, argv: *mut *mut c_char, config: Config) {
    unsafe {
        ptr::copy_nonoverlapping(
            (&raw const config).cast::<u8>(),
            (&raw mut rtsConfig).cast::<u8>(),
            112,
        );
        let original = argc.read();
        if original < 1 || argv.is_null() {
            fail(c"invalid Rust RTS arguments: %s".as_ptr(), c"".as_ptr());
        }
        let environment = if config.enabled == 0 || config.enabled == 2 {
            ptr::null_mut()
        } else {
            getenv(c"GHCRTS".as_ptr())
        };
        let capacity = (original as usize)
            .checked_add(option_count(config.options))
            .and_then(|n| n.checked_add(option_count(environment)))
            .and_then(|n| n.checked_add(1))
            .filter(|&n| n <= c_int::MAX as usize)
            .unwrap_or_else(|| fail(c"too many Rust RTS options: %s".as_ptr(), c"".as_ptr()));
        let args = stgMallocBytes(
            capacity * size_of::<*mut c_char>(),
            c"setupRtsFlags".as_ptr(),
        )
        .cast::<*mut c_char>();
        rts_argv = args;
        rts_argv_size = capacity as c_int;
        rts_argc = 0;
        append_options(config.options, 4, args, capacity);
        append_options(environment, config.enabled, args, capacity);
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

        let mut tick = read::<i64>(MISC_TICK_TIME);
        if tick == 0 {
            field(CONC_CONTEXT_TIME, 0_i64);
            if HAVE_PREEMPTION_VALUE != 0 {
                field(GC_IDLE_DELAY, 0_i64);
                field(GC_DO_IDLE, false);
            }
            field(PROF_HEAP_INTERVAL, 0_i64);
        } else {
            let context = read::<i64>(CONC_CONTEXT_TIME);
            if context > 0 {
                tick = tick.min(context);
            }
            if HAVE_PREEMPTION_VALUE != 0 {
                let idle = read::<i64>(GC_IDLE_DELAY);
                if idle > 0 {
                    tick = tick.min(idle);
                }
            }
            let heap = read::<i64>(PROF_HEAP_INTERVAL);
            if heap > 0 {
                tick = tick.min(heap);
            }
            field(MISC_TICK_TIME, tick);
        }
        if tick > 0 {
            field(
                CONC_CONTEXT_TICKS,
                (read::<i64>(CONC_CONTEXT_TIME).max(0) as u64 / tick as u64) as c_int,
            );
            field(
                PROF_HEAP_TICKS,
                (read::<i64>(PROF_HEAP_INTERVAL).max(0) as u64 / tick as u64) as u32,
            );
        } else {
            field(CONC_CONTEXT_TICKS, 0_i32);
            field(PROF_HEAP_TICKS, 0_u32);
        }
        if read::<u32>(GC_STACK_BUFFER) > read::<u32>(GC_STACK_CHUNK) / 2 {
            errorBelch(
                c"stack chunk buffer size (-kb) must be less than 50%% of the stack chunk size (-kc)"
                    .as_ptr(),
            );
            stg_exit(1);
        }
        let mut max_heap = read::<u32>(GC_MAX_HEAP);
        let suggested = read::<u32>(GC_HEAP_SUGGESTION);
        if max_heap != 0 && suggested > max_heap {
            errorBelch(c"Maximum heap size (-M) is smaller than suggested heap size (-H)".as_ptr());
            max_heap = suggested;
            field(GC_MAX_HEAP, max_heap);
        }
        let mut min_alloc = read::<u32>(GC_MIN_ALLOC);
        if max_heap != 0 && min_alloc > max_heap {
            errorBelch(
                c"maximum heap size (-M) is smaller than minimum alloc area size (-A)".as_ptr(),
            );
            min_alloc = max_heap;
            field(GC_MIN_ALLOC, min_alloc);
        }
        let nursery = read::<i32>(GC_NURSERY_CHUNK);
        if nursery == -1 {
            field(
                GC_NURSERY_CHUNK,
                if min_alloc as u64 * BLOCK_BYTES as u64 >= 16 * 1024 * 1024 {
                    (4 * 1024 * 1024 / BLOCK_BYTES) as i32
                } else {
                    0_i32
                },
            );
        } else if nursery > 0 && nursery as u64 > min_alloc as u64 {
            errorBelch(
                c"warning: nursery chunk size (-n) is bigger than minimum alloc area size (-A), disabling nursery chunking"
                    .as_ptr(),
            );
            field(GC_NURSERY_CHUNK, 0_i32);
        }
        if cfg!(ghc_rts_threaded) {
            field(
                PAR_BALANCE_GEN,
                if min_alloc as u64 * BLOCK_BYTES as u64 >= 32 * 1024 * 1024 {
                    0_u32
                } else {
                    1_u32
                },
            );
        }
    }
}

/// Report whether the selected RTS flags request GC statistics.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getRTSStatsEnabled() -> c_int {
    (unsafe { read::<u32>(GC_GIVE_STATS) } != 0) as c_int
}
