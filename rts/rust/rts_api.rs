use core::ffi::c_void;

/*
Note [RTS API scalar payloads]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The C wrapper removes the closure tag and selects the payload for its RTS
way. It passes a word-aligned pointer. Rust reads the declared scalar type.
*/
unsafe fn read_scalar<T: Copy>(payload: *const c_void) -> T {
    unsafe { (payload as *const T).read() }
}

core::arch::global_asm!(".hidden ghc_rust_rts_get_char");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int8");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int16");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int32");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int64");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word8");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word16");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word32");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word64");
core::arch::global_asm!(".hidden ghc_rust_rts_get_float");
core::arch::global_asm!(".hidden ghc_rust_rts_get_double");
core::arch::global_asm!(".hidden ghc_rust_rts_get_pointer");
core::arch::global_asm!(".hidden ghc_rust_rts_get_bool");

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_char(payload: *const c_void) -> u32 {
    unsafe { read_scalar::<usize>(payload) as u32 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int(payload: *const c_void) -> i64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int8(payload: *const c_void) -> i8 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int16(payload: *const c_void) -> i16 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int32(payload: *const c_void) -> i32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int64(payload: *const c_void) -> i64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word(payload: *const c_void) -> u64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word8(payload: *const c_void) -> u8 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word16(payload: *const c_void) -> u16 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word32(payload: *const c_void) -> u32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word64(payload: *const c_void) -> u64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_float(payload: *const c_void) -> f32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_double(payload: *const c_void) -> f64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_pointer(payload: *const c_void) -> *mut c_void {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_rts_get_bool(tag: usize, constructor_tag: usize) -> i64 {
    if tag != 0 {
        (tag - 1) as i64
    } else if constructor_tag == 0 {
        0
    } else {
        1
    }
}
