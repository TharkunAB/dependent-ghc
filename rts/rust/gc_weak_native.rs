#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("GC_WEAK_LAYOUT_RS"));

const WEAK_PTRS: u32 = 0;
const WEAK_THREADS: u32 = 1;
const WEAK_DONE: u32 = 2;
static WEAK_STAGE: AtomicU32 = AtomicU32::new(WEAK_PTRS);

unsafe extern "C" {
    static RtsFlags: u8;
    static N: u32;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut generations: *mut u8;
    static mut g0: *mut u8;
    static mut oldest_gen: *mut u8;
    static mut gc_threads: *mut *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_DEAD_WEAK_info: u8;
    static stg_NO_FINALIZER_closure: u8;
    fn getMyTask() -> *mut u8;
    fn isAlive(closure: *mut u8) -> *mut u8;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_live_weak(gct: *mut u8, weak: *mut u8);
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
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
unsafe fn generation_at(index: usize) -> *mut u8 {
    unsafe { generations.add(index * GEN_BYTES) }
}

#[inline]
fn end_tso_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn nonmoving() -> bool {
    unsafe {
        ptr::addr_of!(RtsFlags)
            .add(FLAGS_NONMOVING)
            .cast::<bool>()
            .read()
    }
}

#[inline]
unsafe fn gc_thread() -> *mut u8 {
    unsafe {
        let task = getMyTask();
        let cap = read::<*mut u8>(task, TASK_CAP);
        if cap.is_null() {
            barf(c"native weak GC: current Task has no Capability".as_ptr());
        }
        let cap_no = read::<u32>(cap, CAP_NO) as usize;
        gc_threads.add(cap_no).read()
    }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn closure_generation(pointer: *mut u8) -> *mut u8 {
    unsafe { read(descriptor_for(pointer), BDESC_GEN) }
}

unsafe fn tidy_thread_list(generation: *mut u8) {
    unsafe {
        let mut previous = generation.add(GEN_OLD_THREADS).cast::<*mut u8>();
        let mut thread = previous.read();
        while thread != end_tso_queue() {
            let live = isAlive(thread);
            if !live.is_null() {
                thread = live;
            }
            let next = read::<*mut u8>(thread, TSO_GLOBAL_LINK);
            if live.is_null() {
                previous = thread.add(TSO_GLOBAL_LINK).cast();
            } else {
                previous.write(next);
                let new_gen = closure_generation(thread);
                write(
                    thread,
                    TSO_GLOBAL_LINK,
                    read::<*mut u8>(new_gen, GEN_THREADS),
                );
                write(new_gen, GEN_THREADS, thread);
            }
            thread = next;
        }
    }
}

unsafe fn tidy_weak_list(generation: *mut u8, gct: *mut u8) -> bool {
    unsafe {
        if nonmoving() && generation == oldest_gen {
            if !read::<*mut u8>(generation, GEN_OLD_WEAK_LIST).is_null() {
                barf(c"native weak GC: nonmoving oldest weak list is not empty".as_ptr());
            }
            return false;
        }
        let mut found = false;
        let mut previous = generation.add(GEN_OLD_WEAK_LIST).cast::<*mut u8>();
        let mut weak = previous.read();
        while !weak.is_null() {
            let info = read::<*const u8>(weak, WEAK_INFO);
            if info == ptr::addr_of!(stg_DEAD_WEAK_info) {
                let next = read::<*mut u8>(weak, WEAK_LINK);
                previous.write(next);
                weak = next;
                continue;
            }
            let kind = info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize;
            if kind != TYPE_WEAK_VALUE {
                barf(c"native weak GC: old weak list contains a different closure".as_ptr());
            }
            let key = read::<*mut u8>(weak, WEAK_KEY);
            let live_key = isAlive(key);
            if live_key.is_null() {
                previous = weak.add(WEAK_LINK).cast();
                weak = previous.read();
                continue;
            }
            write(weak, WEAK_KEY, live_key);
            let new_gen = closure_generation(weak);
            let no = read::<u32>(new_gen, GEN_NO);
            write(gct, GCT_EVAC_GEN, no);
            write(gct, GCT_FAILED_TO_EVAC, false);
            ghc_rust_gc_scavenge_live_weak(gct, weak);
            if read::<bool>(gct, GCT_FAILED_TO_EVAC) {
                write(gct, GCT_FAILED_TO_EVAC, false);
                ghc_rust_gc_record_mutable(gct, weak, no);
            }
            let next = read::<*mut u8>(weak, WEAK_LINK);
            previous.write(next);
            write(weak, WEAK_LINK, read::<*mut u8>(new_gen, GEN_WEAK_LIST));
            write(new_gen, GEN_WEAK_LIST, weak);
            weak = next;
            found = true;
        }
        found
    }
}

unsafe fn resurrect_unreachable_threads(
    generation: *mut u8,
    resurrected: *mut *mut u8,
    gct: *mut u8,
) -> bool {
    unsafe {
        let mut found = false;
        let mut thread = read::<*mut u8>(generation, GEN_OLD_THREADS);
        while thread != end_tso_queue() {
            let next = read::<*mut u8>(thread, TSO_GLOBAL_LINK);
            let state = read::<u16>(thread, TSO_WHAT_NEXT) as usize;
            if state == THREAD_KILLED_VALUE || state == THREAD_COMPLETE_VALUE {
                write(thread, TSO_GLOBAL_LINK, end_tso_queue());
            } else {
                let mut live = thread;
                ghc_rust_gc_evacuate_root(gct, &raw mut live);
                write(live, TSO_GLOBAL_LINK, resurrected.read());
                resurrected.write(live);
                found = true;
            }
            thread = next;
        }
        write(generation, GEN_OLD_THREADS, end_tso_queue());
        found
    }
}

unsafe fn collect_dead_weak_ptrs(generation: *mut u8, dead: *mut *mut u8, gct: *mut u8) {
    unsafe {
        let mut weak = read::<*mut u8>(generation, GEN_OLD_WEAK_LIST);
        while !weak.is_null() {
            if read::<*mut u8>(weak, WEAK_CFINALIZERS)
                != ptr::addr_of!(stg_NO_FINALIZER_closure).cast_mut()
            {
                ghc_rust_gc_evacuate_root(gct, weak.add(WEAK_VALUE).cast());
            }
            ghc_rust_gc_evacuate_root(gct, weak.add(WEAK_FINALIZER).cast());
            let next = read::<*mut u8>(weak, WEAK_LINK);
            write(weak, WEAK_LINK, dead.read());
            dead.write(weak);
            weak = next;
        }
    }
}

// Note [Weak GC traversal]
// ~~~~~~~~~~~~~~~~~~~~~~~~
// The collector runs this sequence after each complete scavenging pass.
// First promote reachable threads and weak keys. Then resurrect remaining
// runnable threads. Finally retain finalizers for weak keys that stayed dead.
// A pass that discovers roots returns true so the collector scavenges again.

/// Move newly allocated weak pointers into generation zero before collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn collectFreshWeakPtrs() {
    unsafe {
        let count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        for index in 0..count {
            let cap = capabilities.add(index).read();
            let tail = read::<*mut u8>(cap, CAP_WEAK_TL);
            if !tail.is_null() {
                let head = read::<*mut u8>(cap, CAP_WEAK_HD);
                if head.is_null() {
                    barf(c"native weak GC: weak tail without head".as_ptr());
                }
                write(tail, WEAK_LINK, read::<*mut u8>(g0, GEN_WEAK_LIST));
                write(g0, GEN_WEAK_LIST, head);
                write(cap, CAP_WEAK_HD, ptr::null_mut::<u8>());
                write(cap, CAP_WEAK_TL, ptr::null_mut::<u8>());
            } else if !read::<*mut u8>(cap, CAP_WEAK_HD).is_null() {
                barf(c"native weak GC: weak head without tail".as_ptr());
            }
        }
    }
}

/// Evacuate weak pointer objects and update their list links.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markWeakPtrList() {
    unsafe {
        let gct = gc_thread();
        let collected = AtomicU32::from_ptr(ptr::addr_of!(N).cast_mut()).load(Ordering::Relaxed);
        for index in 0..=collected as usize {
            let generation = generation_at(index);
            let mut slot = generation.add(GEN_WEAK_LIST).cast::<*mut u8>();
            while !slot.read().is_null() {
                ghc_rust_gc_evacuate_root(gct, slot);
                let weak = slot.read();
                slot = weak.add(WEAK_LINK).cast();
            }
        }
    }
}

/// Move current weak lists to the old lists before weak-key traversal.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initWeakForGC() {
    unsafe {
        let collected = AtomicU32::from_ptr(ptr::addr_of!(N).cast_mut()).load(Ordering::Relaxed);
        let mut oldest = collected as usize;
        if nonmoving() && collected == read::<u32>(oldest_gen, GEN_NO) {
            if oldest == 0 {
                barf(c"native weak GC: nonmoving generation zero".as_ptr());
            }
            oldest -= 1;
        }
        for index in 0..=oldest {
            let generation = generation_at(index);
            write(
                generation,
                GEN_OLD_WEAK_LIST,
                read::<*mut u8>(generation, GEN_WEAK_LIST),
            );
            write(generation, GEN_WEAK_LIST, ptr::null_mut::<u8>());
        }
        WEAK_STAGE.store(WEAK_THREADS, Ordering::Relaxed);
    }
}

/// Traverse weak keys and threads after one complete scavenging pass.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn traverseWeakPtrList(
    dead: *mut *mut u8,
    resurrected: *mut *mut u8,
) -> bool {
    unsafe {
        let stage = WEAK_STAGE.load(Ordering::Relaxed);
        if stage == WEAK_DONE {
            return false;
        }
        let gct = gc_thread();
        let count =
            AtomicU32::from_ptr(ptr::addr_of!(N).cast_mut()).load(Ordering::Relaxed) as usize + 1;
        if stage == WEAK_THREADS {
            for index in 0..count {
                tidy_thread_list(generation_at(index));
            }
            let mut found = false;
            for index in 0..count {
                found |= tidy_weak_list(generation_at(index), gct);
            }
            if found {
                return true;
            }
            for index in 0..count {
                found |= resurrect_unreachable_threads(generation_at(index), resurrected, gct);
            }
            WEAK_STAGE.store(WEAK_PTRS, Ordering::Relaxed);
            if found {
                return true;
            }
        } else if stage != WEAK_PTRS {
            barf(c"native weak GC: invalid traversal stage".as_ptr());
        }
        let mut found = false;
        for index in 0..count {
            found |= tidy_weak_list(generation_at(index), gct);
        }
        if !found {
            for index in 0..count {
                collect_dead_weak_ptrs(generation_at(index), dead, gct);
            }
            WEAK_STAGE.store(WEAK_DONE, Ordering::Relaxed);
        }
        true
    }
}
