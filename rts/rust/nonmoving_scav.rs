use core::sync::atomic::{AtomicU8, Ordering};

core::arch::global_asm!(".hidden ghc_rust_next_unmarked_block");

/// Find the next block that this collection must scavenge.
///
/// # Safety
///
/// `bitmap` contains at least `end` bytes. Each mark is read after the
/// previous block has been scavenged by C.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_next_unmarked_block(bitmap: *const u8, start: u16, end: u16) -> u16 {
    for index in start..end {
        let mark = unsafe { AtomicU8::from_ptr(bitmap.add(index as usize).cast_mut()) };
        if mark.load(Ordering::Relaxed) == 0 {
            return index;
        }
    }
    end
}
