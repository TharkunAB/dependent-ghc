#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_char;
#[cfg(ghc_rts_threaded)]
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU16, AtomicUsize, Ordering};

include!(env!("GC_EVAC_SPECIAL_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static mut static_flag: u32;
    static mut prev_static_flag: u32;
    static major_gc: bool;
    static deadlock_detect_gc: bool;
    static unload_mark_needed: bool;
    static stg_TSO_info: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_threaded)]
    fn yieldThread();
    fn markObjectCode(closure: *mut u8);
    fn ghc_rust_gc_evacuate_marked(gct: *mut u8, closure: *mut u8, descriptor: *mut u8);
    fn ghc_rust_gc_evacuate_compact(gct: *mut u8, closure: *mut u8, descriptor: *mut u8);
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_mark_nonmoving(gct: *mut u8, closure: *mut u8);
    fn ghc_rust_gc_evacuate_complex(
        gct: *mut u8,
        slot: *mut *mut u8,
        closure: *mut u8,
        descriptor: *mut u8,
        info: *mut u8,
        tag: usize,
        closure_type: u32,
    );
    fn ghc_rust_gc_copy_fixed(
        gct: *mut u8,
        slot: *mut *mut u8,
        source: *mut u8,
        info: *mut u8,
        words: u32,
        generation: u32,
        tag: usize,
    );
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
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
#[cfg(ghc_rts_threaded)]
unsafe fn spin_lock(generation: *mut u8) {
    unsafe {
        let lock = AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast());
        if lock
            .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return;
        }
        loop {
            for _ in 0..1000 {
                if lock
                    .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    return;
                }
                spin_loop();
            }
            yieldThread();
        }
    }
}

#[inline]
#[cfg(ghc_rts_threaded)]
unsafe fn spin_unlock(generation: *mut u8) {
    unsafe {
        AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast())
            .store(1, Ordering::Release);
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn spin_lock(_generation: *mut u8) {}

#[cfg(not(ghc_rts_threaded))]
unsafe fn spin_unlock(_generation: *mut u8) {}

unsafe fn static_link_offset(info: *mut u8) -> usize {
    unsafe {
        let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
        let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
        let words = HEADER_WORDS
            .checked_add(pointers)
            .and_then(|n| n.checked_add(nonpointers));
        match words.and_then(|n| n.checked_mul(core::mem::size_of::<usize>())) {
            Some(offset) => offset,
            None => barf(c"native GC: invalid static link offset".as_ptr()),
        }
    }
}

unsafe fn generation_at(index: u32) -> *mut u8 {
    unsafe {
        if index >= flag::<u32>(FLAGS_GENERATIONS) {
            barf(c"native GC: invalid destination generation".as_ptr());
        }
        let address = (generations as usize)
            .checked_add(
                (index as usize)
                    .checked_mul(GEN_BYTES)
                    .unwrap_or_else(|| barf(c"native GC: generation offset overflow".as_ptr())),
            )
            .unwrap_or_else(|| barf(c"native GC: generation address overflow".as_ptr()));
        ptr::with_exposed_provenance_mut(address)
    }
}

unsafe fn workspace_at(gct: *mut u8, index: u32) -> *mut u8 {
    unsafe {
        if index >= flag::<u32>(FLAGS_GENERATIONS) {
            barf(c"native GC: invalid workspace generation".as_ptr());
        }
        let offset = (index as usize)
            .checked_mul(WORKSPACE_BYTES)
            .and_then(|n| n.checked_add(GCT_GENS))
            .unwrap_or_else(|| barf(c"native GC: workspace offset overflow".as_ptr()));
        let address = gct
            .addr()
            .checked_add(offset)
            .unwrap_or_else(|| barf(c"native GC: workspace address overflow".as_ptr()));
        ptr::with_exposed_provenance_mut(address)
    }
}

unsafe fn evacuate_static(gct: *mut u8, closure: *mut u8, info: *mut u8, kind: usize) {
    unsafe {
        if AtomicBool::from_ptr(ptr::addr_of!(unload_mark_needed).cast_mut())
            .load(Ordering::Relaxed)
        {
            markObjectCode(closure);
        }
        #[cfg(ghc_rts_threaded)]
        if flag::<bool>(FLAGS_NONMOVING) {
            if major_gc && !deadlock_detect_gc {
                ghc_rust_gc_mark_nonmoving(gct, closure);
            }
            return;
        }
        let srt = info.sub(INFO_SRT_BACK).cast::<u32>().read();
        let offset = match kind {
            TYPE_THUNK_STATIC => {
                if srt == 0 {
                    return;
                }
                (HEADER_WORDS + 1) * core::mem::size_of::<usize>()
            }
            TYPE_IND_STATIC => (HEADER_WORDS + 1) * core::mem::size_of::<usize>(),
            TYPE_FUN_STATIC => {
                if srt == 0 && info.sub(INFO_PTRS_BACK).cast::<u32>().read() == 0 {
                    return;
                }
                static_link_offset(info)
            }
            TYPE_CONSTR | TYPE_CONSTR_1_0 | TYPE_CONSTR_2_0 | TYPE_CONSTR_1_1 => {
                static_link_offset(info)
            }
            TYPE_CONSTR_0_1 | TYPE_CONSTR_0_2 | TYPE_CONSTR_NOCAF => return,
            _ => barf(c"native GC: unexpected static closure".as_ptr()),
        };
        let link = closure.wrapping_add(offset).cast::<usize>();
        let old = link.read();
        if ((old & STATIC_BITS_VALUE) | prev_static_flag as usize) != STATIC_BITS_VALUE {
            link.write(read(gct, GCT_STATIC_OBJECTS));
            write(
                gct,
                GCT_STATIC_OBJECTS,
                ptr::with_exposed_provenance_mut::<u8>(closure.addr() | static_flag as usize),
            );
        }
    }
}

unsafe fn remove_large_block(block: *mut u8, generation: *mut u8) {
    unsafe {
        let previous = read::<*mut u8>(block, BDESC_BACK);
        let next = read::<*mut u8>(block, BDESC_LINK);
        if previous.is_null() {
            write(generation, GEN_LARGE_OBJECTS, next);
        } else {
            write(previous, BDESC_LINK, next);
        }
        if !next.is_null() {
            write(next, BDESC_BACK, previous);
        }
    }
}

unsafe fn evacuate_large(gct: *mut u8, closure: *mut u8, block: *mut u8) {
    unsafe {
        let old_generation = read::<*mut u8>(block, BDESC_GEN);
        spin_lock(old_generation);
        let flags = AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast()).load(Ordering::Relaxed);
        if flags & BF_EVACUATED_VALUE as u16 != 0 {
            if (read::<u16>(block, BDESC_GEN_NO) as u32) < read::<u32>(gct, GCT_EVAC_GEN) {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
            spin_unlock(old_generation);
            return;
        }
        remove_large_block(block, old_generation);
        let mut destination = read::<u16>(block, BDESC_DEST_NO) as u32;
        if deadlock_detect_gc {
            destination = read(oldest_gen, GEN_NO);
        } else if destination < read::<u32>(gct, GCT_EVAC_GEN) {
            if read::<bool>(gct, GCT_EAGER_PROMOTION) {
                destination = read(gct, GCT_EVAC_GEN);
            } else {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
        }
        let new_generation = generation_at(destination);
        let new_flags = flags | BF_EVACUATED_VALUE as u16;
        AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast()).store(new_flags, Ordering::Release);
        #[cfg(ghc_rts_threaded)]
        if flag::<bool>(FLAGS_NONMOVING) && new_generation == oldest_gen {
            AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast())
                .fetch_or(BF_NONMOVING_VALUE as u16, Ordering::AcqRel);
            if major_gc && !deadlock_detect_gc {
                ghc_rust_gc_mark_nonmoving(gct, closure);
            }
        }
        AtomicPtr::from_ptr(block.add(BDESC_GEN).cast()).store(new_generation, Ordering::Relaxed);
        let new_no = read::<u32>(new_generation, GEN_NO) as u16;
        let to = read::<*mut u8>(new_generation, GEN_TO);
        let dest_no = read::<u32>(to, GEN_NO) as u16;
        AtomicU16::from_ptr(block.add(BDESC_GEN_NO).cast()).store(new_no, Ordering::Relaxed);
        AtomicU16::from_ptr(block.add(BDESC_DEST_NO).cast()).store(dest_no, Ordering::Relaxed);
        if flags & BF_PINNED_VALUE as u16 != 0 {
            if new_generation != old_generation {
                spin_lock(new_generation);
            }
            let old_head = read::<*mut u8>(new_generation, GEN_SCAVENGED_LARGE);
            write(block, BDESC_LINK, old_head);
            write(block, BDESC_BACK, ptr::null_mut::<u8>());
            if !old_head.is_null() {
                write(old_head, BDESC_BACK, block);
            }
            write(new_generation, GEN_SCAVENGED_LARGE, block);
            let count = read::<usize>(new_generation, GEN_N_SCAVENGED_LARGE);
            write(
                new_generation,
                GEN_N_SCAVENGED_LARGE,
                count.wrapping_add(read::<u32>(block, BDESC_BLOCKS) as usize),
            );
            if new_generation != old_generation {
                spin_unlock(new_generation);
            }
        } else {
            let workspace = workspace_at(gct, destination);
            write(
                block,
                BDESC_LINK,
                read::<*mut u8>(workspace, WS_TODO_LARGE_OBJECTS),
            );
            write(workspace, WS_TODO_LARGE_OBJECTS, block);
        }
        spin_unlock(old_generation);
    }
}

unsafe fn evacuate_blackhole(
    gct: *mut u8,
    slot: *mut *mut u8,
    closure: *mut u8,
    descriptor: *mut u8,
    info: *mut u8,
) -> bool {
    unsafe {
        let mut indirectee = read::<*mut u8>(closure, IND_INDIRECTEE);
        if indirectee.addr() & TAG_MASK_VALUE == 0 {
            let mut indirectee_info =
                AtomicUsize::from_ptr(indirectee.cast()).load(Ordering::Acquire);
            if indirectee_info & 1 != 0 {
                indirectee = ptr::with_exposed_provenance_mut(indirectee_info - 1);
                indirectee_info = AtomicUsize::from_ptr(indirectee.cast()).load(Ordering::Acquire);
            }
            let blocking_owner = [
                ptr::addr_of!(stg_TSO_info).addr(),
                ptr::addr_of!(stg_WHITEHOLE_info).addr(),
                ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info).addr(),
                ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).addr(),
            ];
            if blocking_owner.contains(&indirectee_info) {
                ghc_rust_gc_copy_fixed(
                    gct,
                    slot,
                    closure,
                    info,
                    IND_WORDS as u32,
                    read::<u16>(descriptor, BDESC_DEST_NO) as u32,
                    0,
                );
                return false;
            }
        }
        AtomicPtr::from_ptr(slot).store(indirectee, Ordering::Release);
        true
    }
}

// Note [Special native evacuation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A sequential GC still uses generation locks for large-block list updates.
// BLACKHOLE indirections ask the caller to repeat its loop, so a long chain
// does not consume Rust stack frames.

/// Evacuate a static, large, or blackholed closure.
///
/// Return true when the root slot now points to another closure to evacuate.
///
/// # Safety
///
/// The collector must own all capabilities. `slot` points to a closure root.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_special(
    gct: *mut u8,
    slot: *mut *mut u8,
    closure: *mut u8,
    descriptor: *mut u8,
    info: *mut u8,
    tag: usize,
    closure_type: u32,
) -> bool {
    unsafe {
        if descriptor.is_null() {
            evacuate_static(gct, closure, info, closure_type as usize);
            return false;
        }
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Relaxed)
            as usize;
        #[cfg(ghc_rts_threaded)]
        if flags & BF_NONMOVING_VALUE != 0 {
            if major_gc && !deadlock_detect_gc {
                ghc_rust_gc_mark_nonmoving(gct, closure);
            }
            return false;
        }
        if flags & BF_EVACUATED_VALUE != 0 {
            if (read::<u16>(descriptor, BDESC_GEN_NO) as u32) < read::<u32>(gct, GCT_EVAC_GEN) {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
            return false;
        }
        if flags & BF_COMPACT_VALUE != 0 {
            ghc_rust_gc_evacuate_compact(gct, closure, descriptor);
            return false;
        }
        if flags & BF_LARGE_VALUE != 0 {
            evacuate_large(gct, closure, descriptor);
            return false;
        }
        if flags & BF_MARKED_VALUE != 0 {
            ghc_rust_gc_evacuate_marked(gct, closure, descriptor);
            return false;
        }
        if closure_type as usize == TYPE_BLACKHOLE {
            return evacuate_blackhole(gct, slot, closure, descriptor, info);
        }
        ghc_rust_gc_evacuate_complex(gct, slot, closure, descriptor, info, tag, closure_type);
        false
    }
}
