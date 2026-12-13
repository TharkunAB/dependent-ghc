#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicIsize, Ordering};

include!(env!("GC_THREAD_NATIVE_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8 && GCT_ALIGNMENT == 64 && WORKSPACE_ALIGNMENT == 64);
const _: () = assert!(GCT_BYTES == GCT_GENS && WORKSPACE_BYTES % WORKSPACE_ALIGNMENT == 0);
const _: () = assert!(MUTEX_BYTES == 40 && MUTEX_ALIGNMENT == 8);
const _: () = assert!(CONDITION_BYTES == 48 && CONDITION_ALIGNMENT == 8);

#[repr(C, align(8))]
pub struct NativeMutex([u8; MUTEX_BYTES]);
#[repr(C, align(8))]
pub struct NativeCondition([u8; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[repr(C, align(8))]
pub struct NativeSpinLock([u8; SPINLOCK_BYTES]);

#[unsafe(no_mangle)]
pub static mut N: u32 = 0;
#[unsafe(no_mangle)]
pub static mut gc_threads: *mut *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut n_gc_threads: u32 = 0;
#[unsafe(no_mangle)]
pub static mut major_gc: bool = false;
#[unsafe(no_mangle)]
pub static mut deadlock_detect_gc: bool = false;
#[unsafe(no_mangle)]
pub static mut unload_mark_needed: bool = false;
#[unsafe(no_mangle)]
pub static mut work_stealing: bool = false;
#[unsafe(no_mangle)]
pub static mut static_flag: u32 = 2;
#[unsafe(no_mangle)]
pub static mut prev_static_flag: u32 = 1;

#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_alloc_block_sync: NativeSpinLock = NativeSpinLock([0; SPINLOCK_BYTES]);

#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_entry_mutex: NativeMutex = NativeMutex([0; MUTEX_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_exit_mutex: NativeMutex = NativeMutex([0; MUTEX_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_running_mutex: NativeMutex = NativeMutex([0; MUTEX_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_entry_arrived_cv: NativeCondition = NativeCondition([0; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_entry_start_now_cv: NativeCondition = NativeCondition([0; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_exit_arrived_cv: NativeCondition = NativeCondition([0; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_exit_leave_now_cv: NativeCondition = NativeCondition([0; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_running_cv: NativeCondition = NativeCondition([0; CONDITION_BYTES]);
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut gc_running_threads: usize = 0;
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut n_gc_entered: isize = 0;
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut n_gc_exited: isize = 0;

#[cfg(not(ghc_rts_threaded))]
#[repr(C, align(64))]
pub struct NativeGCThread([u8; GCT_BYTES + GC_MAX_GENERATIONS_VALUE * WORKSPACE_BYTES]);
#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub static mut the_gc_thread: NativeGCThread =
    NativeGCThread([0; GCT_BYTES + GC_MAX_GENERATIONS_VALUE * WORKSPACE_BYTES]);

unsafe extern "C" {
    static RtsFlags: u8;
    static mut capabilities: *mut *mut u8;
    static n_capabilities: u32;
    static mut generations: *mut u8;
    fn allocBlockOnNode(node: u32) -> *mut u8;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgReallocBytes(pointer: *mut c_void, bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgMallocAlignedBytes(bytes: usize, alignment: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn stgFreeAligned(pointer: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_new_wsdeque(size: u32) -> *mut c_void;
    fn ghc_rust_free_wsdeque(deque: *mut c_void);
    fn ghc_rust_push_wsdeque(deque: *mut c_void, element: *mut c_void) -> bool;
    fn ghc_rust_pop_wsdeque(deque: *mut c_void) -> *mut c_void;
    fn ghc_rust_steal_wsdeque_once(deque: *mut c_void) -> *mut c_void;
    fn ghc_rust_steal_wsdeque(deque: *mut c_void) -> *mut c_void;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_init(mutex: *mut c_void, attributes: *const c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_cond_init(condition: *mut c_void, attributes: *const c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_cond_destroy(condition: *mut c_void) -> c_int;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) };
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { read((&raw const RtsFlags).cast(), offset) }
}

#[inline]
unsafe fn workspace(thread: *mut u8, generation: usize) -> *mut u8 {
    thread.wrapping_add(GCT_GENS + generation * WORKSPACE_BYTES)
}

#[cfg(ghc_rts_threaded)]
unsafe fn init_gc_sync() {
    let mutexes = [
        (&raw mut gc_entry_mutex).cast(),
        (&raw mut gc_exit_mutex).cast(),
        (&raw mut gc_running_mutex).cast(),
    ];
    let conditions = [
        (&raw mut gc_entry_arrived_cv).cast(),
        (&raw mut gc_entry_start_now_cv).cast(),
        (&raw mut gc_exit_arrived_cv).cast(),
        (&raw mut gc_exit_leave_now_cv).cast(),
        (&raw mut gc_running_cv).cast(),
    ];
    for mutex in mutexes {
        if unsafe { pthread_mutex_init(mutex, core::ptr::null()) } != 0 {
            unsafe { barf(c"GC mutex initialization failed".as_ptr()) };
        }
    }
    for condition in conditions {
        if unsafe { pthread_cond_init(condition, core::ptr::null()) } != 0 {
            unsafe { barf(c"GC condition initialization failed".as_ptr()) };
        }
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn close_gc_sync() {
    let conditions = [
        (&raw mut gc_running_cv).cast(),
        (&raw mut gc_exit_leave_now_cv).cast(),
        (&raw mut gc_exit_arrived_cv).cast(),
        (&raw mut gc_entry_start_now_cv).cast(),
        (&raw mut gc_entry_arrived_cv).cast(),
    ];
    let mutexes = [
        (&raw mut gc_running_mutex).cast(),
        (&raw mut gc_exit_mutex).cast(),
        (&raw mut gc_entry_mutex).cast(),
    ];
    for condition in conditions {
        if unsafe { pthread_cond_destroy(condition) } != 0 {
            unsafe { barf(c"GC condition shutdown failed".as_ptr()) };
        }
    }
    for mutex in mutexes {
        if unsafe { pthread_mutex_destroy(mutex) } != 0 {
            unsafe { barf(c"GC mutex shutdown failed".as_ptr()) };
        }
    }
}

// Note [Native GC workspace ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Each capability owns one GC thread record. The record contains one aligned
// workspace per generation. Each workspace owns a todo block and a work deque.
// GC thread metadata and deques are released at shutdown. Heap blocks remain
// in the storage manager until it releases the heap.

unsafe fn new_gc_thread(index: u32, thread: *mut u8) {
    unsafe {
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        write_bytes(thread, 0, GCT_BYTES + count * WORKSPACE_BYTES);
        let cap = capabilities.add(index as usize).read();
        write(thread, GCT_CAP, cap);
        write(thread, GCT_THREAD_INDEX, index);
        #[cfg(ghc_rts_threaded)]
        write(thread, GCT_WAKEUP, GC_THREAD_INACTIVE_VALUE);
        let sentinel = static_flag as usize as *mut u8;
        write(thread, GCT_STATIC_OBJECTS, sentinel);
        write(thread, GCT_SCAVENGED_STATIC_OBJECTS, sentinel);
        write(thread, GCT_MUT_LISTS, read::<*mut u8>(cap, CAP_MUT_LISTS));
        write(thread, GCT_EAGER_PROMOTION, true);

        for generation in 0..count {
            let ws = workspace(thread, generation);
            let generation_record = generations.add(generation * GEN_BYTES);
            write(ws, WS_GEN, generation_record);
            write(ws, WS_MY_GCT, thread);

            let descriptor = allocBlockOnNode(read::<u32>(cap, CAP_NODE));
            let destination = read::<*mut u8>(generation_record, GEN_TO);
            write(descriptor, BD_GEN, generation_record);
            write(
                descriptor,
                BD_GEN_NO,
                read::<u32>(generation_record, GEN_NO) as u16,
            );
            write(
                descriptor,
                BD_DEST_NO,
                read::<u32>(destination, GEN_NO) as u16,
            );
            write(descriptor, BD_FLAGS, BF_EVACUATED_VALUE as u16);
            let start = read::<*mut u8>(descriptor, BD_START);
            write(descriptor, BD_FREE, start);
            write(descriptor, BD_BACK, start);
            write(ws, WS_TODO_BD, descriptor);
            write(ws, WS_TODO_FREE, start);
            write(ws, WS_TODO_LIM, start.add(BLOCK_WORDS * WORD_BYTES));
            write(ws, WS_TODO_Q, ghc_rust_new_wsdeque(128));
            write(ws, WS_TODO_SEG, END_NONMOVING_TODO_VALUE as *mut u8);
        }
    }
}

/// Allocate one initialized GC record and workspace set per new capability.
///
/// # Safety
///
/// Capabilities and generations must already be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initGcThreads(from: u32, to: u32) {
    unsafe {
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        if count == 0 || count > GC_MAX_GENERATIONS_VALUE || to < from {
            barf(c"initGcThreads: invalid generation or capability count".as_ptr());
        }
        #[cfg(ghc_rts_threaded)]
        {
            gc_threads = if from == 0 {
                init_gc_sync();
                stgMallocBytes(to as usize * WORD_BYTES, c"GC threads".as_ptr()).cast()
            } else {
                stgReallocBytes(
                    gc_threads.cast(),
                    to as usize * WORD_BYTES,
                    c"GC threads".as_ptr(),
                )
                .cast()
            };
            for index in from..to {
                let thread = stgMallocAlignedBytes(
                    GCT_BYTES + count * WORKSPACE_BYTES,
                    GCT_ALIGNMENT,
                    c"GC thread".as_ptr(),
                )
                .cast::<u8>();
                gc_threads.add(index as usize).write(thread);
                new_gc_thread(index, thread);
            }
        }
        #[cfg(not(ghc_rts_threaded))]
        {
            if from != 0 || to != 1 {
                barf(c"initGcThreads: non-threaded RTS requires one capability".as_ptr());
            }
            gc_threads = stgMallocBytes(WORD_BYTES, c"GC threads".as_ptr()).cast();
            let thread = (&raw mut the_gc_thread).cast::<u8>();
            gc_threads.write(thread);
            new_gc_thread(0, thread);
        }
    }
}

/// Free GC metadata and work deques after GC workers have stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeGcThreads() {
    unsafe {
        if gc_threads.is_null() {
            return;
        }
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        for index in 0..n_capabilities {
            let thread = gc_threads.add(index as usize).read();
            for generation in 0..count {
                let ws = workspace(thread, generation);
                ghc_rust_free_wsdeque(read::<*mut c_void>(ws, WS_TODO_Q));
            }
            #[cfg(ghc_rts_threaded)]
            stgFreeAligned(thread.cast());
        }
        #[cfg(ghc_rts_threaded)]
        close_gc_sync();
        stgFree(gc_threads.cast());
        gc_threads = null_mut();
    }
}

/// Allocate a concurrent work deque backed by Rust storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newWSDeque(size: u32) -> *mut c_void {
    unsafe { ghc_rust_new_wsdeque(size) }
}

/// Release a work deque after its owner and thieves have stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeWSDeque(deque: *mut c_void) {
    unsafe { ghc_rust_free_wsdeque(deque) }
}

/// Push one item at the deque's owner end.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pushWSDeque(deque: *mut c_void, element: *mut c_void) -> bool {
    unsafe { ghc_rust_push_wsdeque(deque, element) }
}

/// Pop one item at the deque's owner end.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn popWSDeque(deque: *mut c_void) -> *mut c_void {
    unsafe { ghc_rust_pop_wsdeque(deque) }
}

/// Attempt one work steal and return null on contention.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stealWSDeque_(deque: *mut c_void) -> *mut c_void {
    unsafe { ghc_rust_steal_wsdeque_once(deque) }
}

/// Steal one item or return null when the deque is empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stealWSDeque(deque: *mut c_void) -> *mut c_void {
    unsafe { ghc_rust_steal_wsdeque(deque) }
}

/// Return an approximate count of deque elements.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dequeElements(deque: *mut u8) -> isize {
    unsafe {
        let top = AtomicIsize::from_ptr(deque.add(WSDEQUE_TOP).cast()).load(Ordering::Acquire);
        let bottom =
            AtomicIsize::from_ptr(deque.add(WSDEQUE_BOTTOM).cast()).load(Ordering::Acquire);
        bottom.saturating_sub(top).max(0)
    }
}

/// Report whether the deque appears empty.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn looksEmptyWSDeque(deque: *mut u8) -> bool {
    unsafe { dequeElements(deque) <= 0 }
}

/// Drop all deque elements after concurrent thieves have stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn discardElements(deque: *mut u8) {
    unsafe {
        let bottom =
            AtomicIsize::from_ptr(deque.add(WSDEQUE_BOTTOM).cast()).load(Ordering::Relaxed);
        AtomicIsize::from_ptr(deque.add(WSDEQUE_TOP).cast()).store(bottom, Ordering::Relaxed);
    }
}
