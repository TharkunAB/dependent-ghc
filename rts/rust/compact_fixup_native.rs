#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};
use core::{ptr, slice};

include!(env!("COMPACT_FIXUP_NATIVE_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = core::mem::size_of::<usize>();

#[repr(C)]
struct FixupEntry {
    old: usize,
    new: Ptr,
}

unsafe extern "C" {
    static g0: Ptr;
    static mblock_address_space: u8;
    #[cfg(ghc_rts_debug)]
    static RtsFlags: u8;
    #[cfg(ghc_rts_threaded)]
    static mut sm_mutex: u8;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(memory: *mut c_void);
    fn qsort(
        base: *mut c_void,
        count: usize,
        width: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> c_int,
    );
    fn debugBelch(format: *const c_char, ...);
    #[cfg(any(ghc_rts_threaded, ghc_rts_debug))]
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: Ptr, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn descriptor_for(pointer: *const u8) -> Ptr {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn heap_alloced(pointer: Ptr) -> bool {
    unsafe {
        let range = &raw const mblock_address_space;
        let begin = read::<usize>(range, HEAP_RANGE_BEGIN);
        let end = read::<usize>(range, HEAP_RANGE_END);
        pointer.addr() >= begin && pointer.addr() < end
    }
}

#[inline]
unsafe fn sm_lock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_lock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"compact fixup: SM lock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn sm_unlock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"compact fixup: SM unlock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn info_type(info: Ptr) -> usize {
    unsafe { info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize }
}

// Note [Compact import pointer fixup]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The imported block header stores its serialized address in self. Build a
// sorted table from those old addresses to the allocated blocks. Adjust each
// internal pointer and preserve its tag. A pointer to a static constructor
// stays unchanged. Publish the compact to the GC after all block fields are
// updated, including when a pointer cannot be adjusted.

unsafe fn find_pointer(entries: &[FixupEntry], address: usize) -> Option<&FixupEntry> {
    let end = entries.partition_point(|entry| entry.old <= address);
    if end == 0 {
        return None;
    }
    let entry = &entries[end - 1];
    let descriptor = descriptor_for(entry.new);
    let blocks = unsafe { read::<u32>(descriptor, BD_BLOCKS) as usize };
    (address < entry.old.wrapping_add(blocks * BLOCK_BYTES)).then_some(entry)
}

unsafe fn fixup_one(entries: &[FixupEntry], slot: *mut Ptr) -> bool {
    unsafe {
        let tagged = slot.read();
        let tag = tagged.addr() & TAG_MASK_VALUE;
        let closure = tagged.map_addr(|address| address & !TAG_MASK_VALUE);
        let Some(entry) = find_pointer(entries, closure.addr()) else {
            return !heap_alloced(closure);
        };
        if entry.old != entry.new.addr() {
            let fixed = closure
                .addr()
                .wrapping_sub(entry.old)
                .wrapping_add(entry.new.addr())
                .wrapping_add(tag);
            slot.write(ptr::with_exposed_provenance_mut(fixed));
        }
        true
    }
}

unsafe extern "C" fn compare_entries(left: *const c_void, right: *const c_void) -> c_int {
    let left = unsafe { (*(left.cast::<FixupEntry>())).old };
    let right = unsafe { (*(right.cast::<FixupEntry>())).old };
    if left < right {
        -1
    } else if left > right {
        1
    } else {
        0
    }
}

unsafe fn scan_block(block: Ptr, mut visit: impl FnMut(*mut Ptr) -> bool) -> bool {
    unsafe {
        let descriptor = descriptor_for(block);
        let start = read::<Ptr>(descriptor, BD_START);
        let free = read::<Ptr>(descriptor, BD_FREE);
        let mut object = start.add(COMPACT_BLOCK_BYTES);
        while object.addr() < free.addr() {
            let info = read::<Ptr>(object, 0);
            let ty = info_type(info);
            let bytes = if ty == CONSTR_1_0 || ty == CONSTR_0_1 {
                if ty == CONSTR_1_0 && !visit(object.add(HEADER_BYTES).cast()) {
                    return false;
                }
                HEADER_BYTES + WORD_BYTES
            } else if ty == CONSTR_2_0 || ty == CONSTR_1_1 || ty == CONSTR_0_2 {
                if ty == CONSTR_2_0 && !visit(object.add(HEADER_BYTES + WORD_BYTES).cast()) {
                    return false;
                }
                if ty != CONSTR_0_2 && !visit(object.add(HEADER_BYTES).cast()) {
                    return false;
                }
                HEADER_BYTES + 2 * WORD_BYTES
            } else if ty == CONSTR || ty == PRIM || ty == CONSTR_NOCAF {
                let pointers = read::<u32>(info.sub(INFO_PTRS_BACK), 0) as usize;
                let nonpointers = read::<u32>(info.sub(INFO_NPTRS_BACK), 0) as usize;
                for index in 0..pointers {
                    if !visit(object.add(HEADER_BYTES + index * WORD_BYTES).cast()) {
                        return false;
                    }
                }
                HEADER_BYTES + (pointers + nonpointers) * WORD_BYTES
            } else if ty == ARR_WORDS {
                ARR_HEADER_BYTES
                    + read::<usize>(object, ARR_BYTES).div_ceil(WORD_BYTES) * WORD_BYTES
            } else if ty == MUT_ARR_PTRS_FROZEN_CLEAN || ty == MUT_ARR_PTRS_FROZEN_DIRTY {
                let pointers = read::<usize>(object, MUT_ARRAY_PTRS);
                for index in 0..pointers {
                    if !visit(
                        object
                            .add(MUT_ARRAY_HEADER_BYTES + index * WORD_BYTES)
                            .cast(),
                    ) {
                        return false;
                    }
                }
                MUT_ARRAY_HEADER_BYTES + read::<usize>(object, MUT_ARRAY_SIZE) * WORD_BYTES
            } else if ty == SMALL_MUT_ARR_PTRS_FROZEN_CLEAN || ty == SMALL_MUT_ARR_PTRS_FROZEN_DIRTY
            {
                let pointers = read::<usize>(object, SMALL_ARRAY_PTRS);
                for index in 0..pointers {
                    if !visit(
                        object
                            .add(SMALL_ARRAY_HEADER_BYTES + index * WORD_BYTES)
                            .cast(),
                    ) {
                        return false;
                    }
                }
                SMALL_ARRAY_HEADER_BYTES + pointers * WORD_BYTES
            } else if ty == COMPACT_NFDATA && object == start.add(COMPACT_BLOCK_BYTES) {
                COMPACT_BYTES
            } else {
                debugBelch(
                    c"Invalid non-NFData closure (type %d) in Compact\n".as_ptr(),
                    ty as c_int,
                );
                return false;
            };
            object = object.add(bytes);
        }
        true
    }
}

unsafe fn fixup_loop(first: Ptr, root: &mut Ptr) -> bool {
    unsafe {
        let mut count = 0usize;
        let mut block = first;
        loop {
            count += 1;
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if block.is_null() || read::<Ptr>(block, COMPACT_BLOCK_OWNER).is_null() {
                break;
            }
        }
        let memory = stgMallocBytes(
            count * core::mem::size_of::<FixupEntry>(),
            c"build_fixup_table".as_ptr(),
        );
        let entries = slice::from_raw_parts_mut(memory.cast::<FixupEntry>(), count);
        block = first;
        for entry in entries.iter_mut() {
            *entry = FixupEntry {
                old: read::<Ptr>(block, COMPACT_BLOCK_SELF).addr(),
                new: block,
            };
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
        }
        qsort(
            memory,
            count,
            core::mem::size_of::<FixupEntry>(),
            compare_entries,
        );
        block = first;
        let mut ok = true;
        loop {
            if !scan_block(block, |slot| fixup_one(entries, slot)) {
                ok = false;
                break;
            }
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if block.is_null() || read::<Ptr>(block, COMPACT_BLOCK_OWNER).is_null() {
                break;
            }
        }
        if ok {
            ok = fixup_one(entries, root as *mut Ptr);
        }
        stgFree(memory);
        ok
    }
}

#[inline]
unsafe fn link_remove(descriptor: Ptr, list: *mut Ptr) {
    unsafe {
        let back = read::<Ptr>(descriptor, BD_BACK);
        let next = read::<Ptr>(descriptor, BD_LINK);
        if back.is_null() {
            list.write(next);
        } else {
            write(back, BD_LINK, next);
        }
        if !next.is_null() {
            write(next, BD_BACK, back);
        }
    }
}

#[inline]
unsafe fn link_onto(descriptor: Ptr, list: *mut Ptr) {
    unsafe {
        let old = list.read();
        write(descriptor, BD_LINK, old);
        write(descriptor, BD_BACK, ptr::null_mut::<u8>());
        if !old.is_null() {
            write(old, BD_BACK, descriptor);
        }
        list.write(descriptor);
    }
}

/// Adjust pointers in an imported compact and publish it to the GC.
///
/// # Safety
///
/// `compact` must be a complete imported compact. `root` must be a closure
/// pointer from its serialized block addresses or a static constructor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactFixupPointers(compact: Ptr, mut root: Ptr) -> Ptr {
    unsafe {
        let first = compact.sub(COMPACT_BLOCK_BYTES);
        let mut block = first;
        loop {
            let next = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if next.is_null() {
                write(compact, COMPACT_LAST, block);
                break;
            }
            block = next;
        }

        block = first;
        let mut needs_fixup = false;
        loop {
            if read::<Ptr>(block, COMPACT_BLOCK_SELF) != block {
                needs_fixup = true;
                break;
            }
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if block.is_null() || read::<Ptr>(block, COMPACT_BLOCK_OWNER).is_null() {
                break;
            }
        }
        if needs_fixup && !fixup_loop(first, &mut root) {
            root = ptr::null_mut();
        }

        block = first;
        let mut nursery = first;
        let mut total_words = 0usize;
        loop {
            write(block, COMPACT_BLOCK_SELF, block);
            let descriptor = descriptor_for(block);
            total_words += read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_WORDS;
            if !read::<Ptr>(block, COMPACT_BLOCK_OWNER).is_null() {
                if read::<Ptr>(descriptor, BD_FREE) != read::<Ptr>(descriptor, BD_START) {
                    nursery = block;
                }
                write(block, COMPACT_BLOCK_OWNER, compact);
            }
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if block.is_null() {
                break;
            }
        }
        write(compact, COMPACT_NURSERY, nursery);
        let descriptor = descriptor_for(nursery);
        write(compact, COMPACT_HP, read::<Ptr>(descriptor, BD_FREE));
        write(
            compact,
            COMPACT_HP_LIM,
            read::<Ptr>(descriptor, BD_START)
                .add(read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_BYTES),
        );
        write(compact, COMPACT_TOTAL_WORDS, total_words);

        let first_descriptor = descriptor_for(first);
        let total_blocks = total_words / BLOCK_WORDS;
        sm_lock();
        let importing = g0.add(GEN_N_IMPORT_BLOCKS).cast::<usize>();
        importing.write(importing.read().wrapping_sub(total_blocks));
        let compact_blocks = g0.add(GEN_N_COMPACT_BLOCKS).cast::<usize>();
        compact_blocks.write(compact_blocks.read().wrapping_add(total_blocks));
        link_remove(first_descriptor, g0.add(GEN_IMPORT_BLOCKS).cast());
        link_onto(first_descriptor, g0.add(GEN_COMPACT_OBJECTS).cast());
        sm_unlock();

        #[cfg(ghc_rts_debug)]
        if !root.is_null() {
            verifyCompact(compact);
        }
        root
    }
}

#[cfg(ghc_rts_debug)]
#[inline]
unsafe fn verify_pointer(compact: Ptr, slot: *mut Ptr) -> bool {
    unsafe {
        let tagged = slot.read();
        let pointer = tagged.map_addr(|address| address & !TAG_MASK_VALUE);
        if !heap_alloced(pointer) {
            return true;
        }
        let descriptor = descriptor_for(pointer);
        let flags = read::<u16>(descriptor, BD_FLAGS) as usize;
        if flags & BF_COMPACT_VALUE == 0 {
            return false;
        }
        let head = if read::<u32>(descriptor, BD_BLOCKS) == 0 {
            read::<Ptr>(descriptor, BD_LINK)
        } else {
            descriptor
        };
        let block = read::<Ptr>(head, BD_START);
        read::<Ptr>(block, COMPACT_BLOCK_OWNER) == compact
    }
}

/// Check the closure pointers of a compact in debug sanity mode.
///
/// # Safety
///
/// `compact` must be a live compact region.
#[cfg(ghc_rts_debug)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn verifyCompact(compact: Ptr) {
    unsafe {
        if !read::<bool>(&raw const RtsFlags, FLAGS_DEBUG_SANITY) {
            return;
        }
        let mut block = compact.sub(COMPACT_BLOCK_BYTES);
        loop {
            if !scan_block(block, |slot| verify_pointer(compact, slot)) {
                barf(c"verifyCompact: invalid compact closure".as_ptr());
            }
            block = read::<Ptr>(block, COMPACT_BLOCK_NEXT);
            if block.is_null() || read::<Ptr>(block, COMPACT_BLOCK_OWNER).is_null() {
                break;
            }
        }
    }
}
