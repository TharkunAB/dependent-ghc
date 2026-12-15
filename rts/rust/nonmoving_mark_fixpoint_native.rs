#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicU16, Ordering};

include!(env!("NONMOVING_MARK_FIXPOINT_LAYOUT_RS"));

type TraceOne = unsafe extern "C" fn(*mut u8, *mut u8, *mut *mut u8);

#[unsafe(no_mangle)]
pub static mut nonmoving_old_threads: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_threads: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_old_weak_ptr_list: *mut u8 = ptr::null_mut();

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    static mut nonmoving_weak_ptr_list: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_DEAD_WEAK_info: u8;
    static stg_NO_FINALIZER_closure: u8;
    static mblock_address_space: u8;
    fn nonmovingIsAlive(closure: *mut u8) -> bool;
    fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8);
    fn ghc_rust_nonmoving_trace_one(queue: *mut u8, closure: *mut u8, origin: *mut *mut u8);
    fn ghc_rust_nonmoving_drain_mark_queue(queue: *mut u8, trace_one: TraceOne);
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
fn end_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn push(queue: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure_(queue, closure) }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

unsafe fn key_is_nonmoving(key: *mut u8) -> bool {
    unsafe {
        let address = key.addr() & !7;
        let range = ptr::addr_of!(mblock_address_space);
        if address < read::<usize>(range, HEAP_BEGIN) || address >= read::<usize>(range, HEAP_END) {
            return false;
        }
        let descriptor = descriptor_for(ptr::with_exposed_provenance_mut(address));
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire);
        flags as usize & BF_NONMOVING_VALUE != 0
    }
}

unsafe fn mark_weak_roots(queue: *mut u8) {
    unsafe {
        let mut weak = nonmoving_old_weak_ptr_list;
        while !weak.is_null() {
            push(queue, weak);
            weak = read(weak, WEAK_LINK);
        }
    }
}

unsafe fn tidy_threads() {
    unsafe {
        let end = end_queue();
        let mut previous = &raw mut nonmoving_old_threads;
        while *previous != end {
            let thread = *previous;
            if thread.is_null() {
                barf(c"native nonmoving mark: null thread list entry".as_ptr());
            }
            let next = read(thread, TSO_GLOBAL_LINK);
            if nonmovingIsAlive(thread) {
                *previous = next;
                write(thread, TSO_GLOBAL_LINK, nonmoving_threads);
                nonmoving_threads = thread;
            } else {
                previous = thread.add(TSO_GLOBAL_LINK).cast();
            }
        }
    }
}

unsafe fn tidy_weaks(queue: *mut u8) -> bool {
    unsafe {
        let mut did_work = false;
        let mut previous = &raw mut nonmoving_old_weak_ptr_list;
        while !(*previous).is_null() {
            let weak = *previous;
            let next = read::<*mut u8>(weak, WEAK_LINK);
            let info = read::<*const u8>(weak, WEAK_INFO);
            if info == ptr::addr_of!(stg_DEAD_WEAK_info) {
                *previous = next;
                continue;
            }
            let key = read::<*mut u8>(weak, WEAK_KEY);
            if !key_is_nonmoving(key) || nonmovingIsAlive(key) {
                for offset in [WEAK_VALUE, WEAK_FINALIZER, WEAK_CFINALIZERS] {
                    push(queue, read(weak, offset));
                }
                did_work = true;
                *previous = next;
                write(weak, WEAK_LINK, nonmoving_weak_ptr_list);
                nonmoving_weak_ptr_list = weak;
            } else {
                previous = weak.add(WEAK_LINK).cast();
            }
        }
        did_work
    }
}

unsafe fn resurrect_threads(queue: *mut u8, resurrected: *mut *mut u8) {
    unsafe {
        let end = end_queue();
        let mut thread = nonmoving_old_threads;
        while thread != end {
            if thread.is_null() {
                barf(c"native nonmoving mark: null dead thread".as_ptr());
            }
            let next = read(thread, TSO_GLOBAL_LINK);
            let state = read::<u16>(thread, TSO_WHAT_NEXT) as usize;
            if state != THREAD_KILLED_VALUE && state != THREAD_COMPLETE_VALUE {
                push(queue, thread);
                write(thread, TSO_GLOBAL_LINK, resurrected.read());
                resurrected.write(thread);
            }
            thread = next;
        }
    }
}

unsafe fn collect_dead_weaks(queue: *mut u8, dead: *mut *mut u8) {
    unsafe {
        let mut weak = nonmoving_old_weak_ptr_list;
        while !weak.is_null() {
            let next = read(weak, WEAK_LINK);
            let cfinalizers = read::<*mut u8>(weak, WEAK_CFINALIZERS);
            if cfinalizers != ptr::addr_of!(stg_NO_FINALIZER_closure).cast_mut() {
                push(queue, read(weak, WEAK_VALUE));
            }
            push(queue, read(weak, WEAK_FINALIZER));
            write(weak, WEAK_LINK, dead.read());
            dead.write(weak);
            weak = next;
        }
        nonmoving_old_weak_ptr_list = ptr::null_mut();
    }
}

unsafe fn finish_threads() {
    unsafe {
        let end = end_queue();
        let mut tail = oldest_gen.add(GEN_THREADS).cast::<*mut u8>();
        while *tail != end {
            if (*tail).is_null() {
                barf(c"native nonmoving mark: null live thread".as_ptr());
            }
            tail = (*tail).add(TSO_GLOBAL_LINK).cast();
        }
        tail.write(nonmoving_threads);
        nonmoving_threads = end;
        nonmoving_old_threads = end;
    }
}

// Note [Sequential nonmoving weak and thread fixpoint]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A weak key becomes live only after all queued roots have been marked.
// Mark its value and finalizers, then repeat until no weak key changes.
// Resurrect threads before the final weak pass and mark dead finalizers last.

/// Move current weak and thread lists to the mark snapshot.
///
/// # Safety
///
/// The caller stops all mutators and owns the oldest generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_prepare_lists(queue: *mut u8, resurrected: *mut u8) {
    unsafe {
        let end = end_queue();
        if !nonmoving_old_threads.is_null() && nonmoving_old_threads != end {
            barf(c"native nonmoving mark: old thread list is not empty".as_ptr());
        }
        if !nonmoving_old_weak_ptr_list.is_null() {
            barf(c"native nonmoving mark: old weak list is not empty".as_ptr());
        }
        nonmoving_threads = end;
        nonmoving_old_threads = read(oldest_gen, GEN_THREADS);
        write(oldest_gen, GEN_THREADS, end);
        let mut tail = oldest_gen.add(GEN_WEAK_LIST).cast::<*mut u8>();
        while !(*tail).is_null() {
            tail = (*tail).add(WEAK_LINK).cast();
        }
        tail.write(nonmoving_weak_ptr_list);
        nonmoving_old_weak_ptr_list = read(oldest_gen, GEN_WEAK_LIST);
        nonmoving_weak_ptr_list = ptr::null_mut();
        write(oldest_gen, GEN_WEAK_LIST, ptr::null_mut::<u8>());
        let mut thread = resurrected;
        while thread != end {
            if thread.is_null() {
                barf(c"native nonmoving mark: null resurrected thread".as_ptr());
            }
            push(queue, thread);
            thread = read(thread, TSO_GLOBAL_LINK);
        }
    }
}

/// Mark queued roots, weak values, and resurrected threads to a fixpoint.
///
/// # Safety
///
/// The caller holds every capability and owns the mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_mark_fixpoint(
    queue: *mut u8,
    dead: *mut *mut u8,
    resurrected: *mut *mut u8,
) {
    unsafe {
        mark_weak_roots(queue);
        loop {
            ghc_rust_nonmoving_drain_mark_queue(queue, ghc_rust_nonmoving_trace_one);
            tidy_threads();
            if !tidy_weaks(queue) {
                break;
            }
        }
        resurrect_threads(queue, resurrected);
        loop {
            ghc_rust_nonmoving_drain_mark_queue(queue, ghc_rust_nonmoving_trace_one);
            if !tidy_weaks(queue) {
                break;
            }
        }
        collect_dead_weaks(queue, dead);
        ghc_rust_nonmoving_drain_mark_queue(queue, ghc_rust_nonmoving_trace_one);
        finish_threads();
    }
}
