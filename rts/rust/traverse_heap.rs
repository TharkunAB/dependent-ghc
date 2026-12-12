use core::ffi::c_void;

core::arch::global_asm!(".hidden ghc_rust_traverse_small_bitmap");

/// Visit selected payload words in their original order.
///
/// A zero bitmap bit marks a pointer. The C callback owns the traversal
/// stack and records each pointer before the next payload word is read.
///
/// # Safety
///
/// `payload` points to `size` readable words. `context` remains valid until
/// this function returns. The callback can update the traversal stack.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_traverse_small_bitmap(
    payload: *mut usize,
    size: u32,
    mut bitmap: usize,
    context: *mut c_void,
    push: unsafe extern "C" fn(*mut c_void, *mut c_void),
) -> *mut usize {
    if size == 0 {
        return payload;
    }
    unsafe {
        for index in 0..size as usize {
            if bitmap & 1 == 0 {
                push(context, payload.add(index).cast::<*mut c_void>().read());
            }
            bitmap >>= 1;
        }
        payload.add(size as usize)
    }
}
