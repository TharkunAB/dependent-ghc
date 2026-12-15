#![no_std]

use core::ptr;
use core::sync::atomic::{AtomicU16, Ordering};

include!(env!("COMPACT_CONTAINS_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static mblock_address_space: u8;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn descriptor_for(pointer: *const u8) -> *const u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance::<u8>(descriptor)
}

/// Report whether a heap pointer belongs to a compact region.
///
/// # Safety
///
/// `what` must be a live closure pointer or a static address.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactContains(compact: *const u8, what: *const u8) -> usize {
    unsafe {
        let range = &raw const mblock_address_space;
        let begin = read::<usize>(range, HEAP_RANGE_BEGIN);
        let end = read::<usize>(range, HEAP_RANGE_END);
        if what.addr() < begin || what.addr() >= end {
            return 0;
        }
        let descriptor = descriptor_for(what);
        let flags = AtomicU16::from_ptr(descriptor.add(BD_FLAGS).cast_mut().cast())
            .load(Ordering::Acquire) as usize;
        if flags & BF_COMPACT_VALUE == 0 {
            return 0;
        }
        if compact.is_null() {
            return 1;
        }
        let head = if read::<u32>(descriptor, BD_BLOCKS) == 0 {
            read::<*const u8>(descriptor, BD_LINK)
        } else {
            descriptor
        };
        let block = read::<*const u8>(head, BD_START);
        (read::<*const u8>(block, COMPACT_OWNER) == compact) as usize
    }
}
