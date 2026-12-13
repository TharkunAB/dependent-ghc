#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
#[cfg(ghc_rts_threaded)]
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicU16, AtomicUsize, Ordering};

include!(env!("GC_COMPACT_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static major_gc: bool;
    static deadlock_detect_gc: bool;
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_mark_nonmoving(gct: *mut u8, closure: *mut u8);
    #[cfg(ghc_rts_threaded)]
    fn yieldThread();
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn descriptor_for(pointer: *const u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[cfg(ghc_rts_threaded)]
unsafe fn lock(generation: *mut u8) {
    unsafe {
        let word = AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast());
        loop {
            if word
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                return;
            }
            for _ in 0..1000 {
                spin_loop();
            }
            yieldThread();
        }
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn unlock(generation: *mut u8) {
    unsafe {
        AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast())
            .store(1, Ordering::Release);
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn lock(_generation: *mut u8) {}

#[cfg(not(ghc_rts_threaded))]
unsafe fn unlock(_generation: *mut u8) {}

unsafe fn remove_double(descriptor: *mut u8, head: *mut *mut u8) {
    unsafe {
        let previous: *mut u8 = read(descriptor, BD_BACK);
        let next: *mut u8 = read(descriptor, BD_LINK);
        if previous.is_null() {
            head.write(next);
        } else {
            write(previous, BD_LINK, next);
        }
        if !next.is_null() {
            write(next, BD_BACK, previous);
        }
    }
}

unsafe fn prepend_double(descriptor: *mut u8, head: *mut *mut u8) {
    unsafe {
        let next = head.read();
        write(descriptor, BD_LINK, next);
        write(descriptor, BD_BACK, ptr::null_mut::<u8>());
        if !next.is_null() {
            write(next, BD_BACK, descriptor);
        }
        head.write(descriptor);
    }
}

// Note [Compact root ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A secondary block points to its group head. The group head's first block
// points to the owning Compact# closure. Only the descriptor of the owner's
// first block belongs to a generation list. Move that descriptor between
// lists. The compact's payload stays at its old address.

/// Move a reachable compact region to its destination generation's live list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_compact(
    gct: *mut u8,
    _closure: *mut u8,
    descriptor: *mut u8,
) {
    unsafe {
        let group_head = if read::<u32>(descriptor, BD_BLOCKS) == 0 {
            read::<*mut u8>(descriptor, BD_LINK)
        } else {
            descriptor
        };
        if group_head.is_null() {
            barf(c"native GC compact: missing head block".as_ptr());
        }
        let block: *mut u8 = read(group_head, BD_START);
        let owner: *mut u8 = read(block, COMPACT_BLOCK_OWNER);
        let head = descriptor_for(owner);
        let flags = AtomicU16::from_ptr(head.add(BD_FLAGS).cast());
        let original_flags = flags.load(Ordering::Acquire) as usize;
        #[cfg(ghc_rts_threaded)]
        if original_flags & BF_NONMOVING_VALUE != 0 {
            if major_gc && !deadlock_detect_gc {
                ghc_rust_gc_mark_nonmoving(gct, owner);
            }
            return;
        }
        let requested = read::<u32>(gct, GCT_EVAC_GEN);
        if original_flags & BF_EVACUATED_VALUE != 0 {
            if (read::<u16>(head, BD_GEN_NO) as u32) < requested {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
            return;
        }

        let generation: *mut u8 = read(head, BD_GEN);
        lock(generation);
        if flags.load(Ordering::Acquire) as usize & BF_EVACUATED_VALUE != 0 {
            if (read::<u16>(head, BD_GEN_NO) as u32) < requested {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
            unlock(generation);
            return;
        }
        remove_double(head, generation.add(GEN_COMPACT_OBJECTS).cast());
        let mut destination_no = read::<u16>(head, BD_DEST_NO) as u32;
        if destination_no < requested {
            if read::<bool>(gct, GCT_EAGER_PROMOTION) {
                destination_no = requested;
            } else {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
        }
        if destination_no
            >= ptr::addr_of!(RtsFlags)
                .add(FLAGS_GENERATIONS)
                .cast::<u32>()
                .read()
        {
            barf(c"native GC compact: invalid destination generation".as_ptr());
        }
        let destination = generations.add(destination_no as usize * GEN_BYTES);
        flags.fetch_or(BF_EVACUATED_VALUE as u16, Ordering::AcqRel);
        #[cfg(ghc_rts_threaded)]
        if ptr::addr_of!(RtsFlags)
            .add(FLAGS_NONMOVING)
            .cast::<bool>()
            .read()
            && destination == oldest_gen
        {
            flags.fetch_or(BF_NONMOVING_VALUE as u16, Ordering::AcqRel);
            if major_gc && !deadlock_detect_gc {
                ghc_rust_gc_mark_nonmoving(gct, owner);
            }
        }
        write(head, BD_GEN, destination);
        write(head, BD_GEN_NO, read::<u32>(destination, GEN_NO) as u16);
        let to: *mut u8 = read(destination, GEN_TO);
        write(head, BD_DEST_NO, read::<u32>(to, GEN_NO) as u16);

        if !read::<*mut u8>(owner, COMPACT_HASH).is_null() {
            let workspace = gct.add(GCT_GENS + destination_no as usize * WORKSPACE_BYTES);
            write(
                head,
                BD_LINK,
                read::<*mut u8>(workspace, WS_TODO_LARGE_OBJECTS),
            );
            write(workspace, WS_TODO_LARGE_OBJECTS, head);
        } else {
            if destination != generation {
                lock(destination);
            }
            prepend_double(head, destination.add(GEN_LIVE_COMPACT_OBJECTS).cast());
            let blocks = read::<usize>(owner, COMPACT_TOTAL_WORDS) / BLOCK_WORDS;
            let count = read::<usize>(destination, GEN_N_LIVE_COMPACT_BLOCKS);
            write(destination, GEN_N_LIVE_COMPACT_BLOCKS, count + blocks);
            if destination != generation {
                unlock(destination);
            }
        }
        unlock(generation);
    }
}
