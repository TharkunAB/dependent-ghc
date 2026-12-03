use core::ffi::{CStr, c_char, c_int};

/// Parse a native I/O manager name and check the available manager mask.
///
/// The C caller checks the flag and result values.
///
/// # Safety
///
/// `name` must point to a terminated string. `flag` must be writable when the
/// requested manager is available.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_parse_io_manager_flag(
    name: *const c_char,
    flag: *mut c_int,
    available: u32,
) -> c_int {
    let requested = match unsafe { CStr::from_ptr(name) }.to_bytes() {
        b"auto" | b"native" | b"posix" => 0,
        b"select" => 1,
        b"selectbis" => 2,
        b"poll" => 3,
        b"mio" => 4,
        b"winio" => 5,
        b"win32-legacy" => 6,
        _ => return 2,
    };

    if requested != 0 && available & (1 << requested) == 0 {
        return 1;
    }
    unsafe { flag.write(requested) };
    0
}

/// Return the byte multiplier for an RTS size suffix, or zero for an unknown suffix.
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_rts_size_unit(suffix: u8, word_size: usize) -> u64 {
    match suffix {
        b't' | b'T' => 1 << 40,
        b'g' | b'G' => 1 << 30,
        b'm' | b'M' => 1 << 20,
        b'k' | b'K' => 1 << 10,
        b'w' | b'W' => word_size as u64,
        b'b' | b'B' | 0 => 1,
        _ => 0,
    }
}
