#![no_std]

use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("MBLOCK_NATIVE_LAYOUT_RS"));

const PROT_NONE: c_int = 0;
const PROT_READ_WRITE: c_int = 3;
const MAP_PRIVATE_ANONYMOUS_NORESERVE: c_int = 0x4022;
const MADV_DONTNEED: c_int = 4;
const MIN_HEAP_ADDRESS: usize = 8 * 1024 * 1024 * 1024;
const DEFAULT_HEAP_HINT: usize = 0x4200_0000_00;

#[repr(C, align(64))]
pub struct MBlockAddressRange {
    begin: usize,
    end: usize,
    padding: [usize; 6],
}

const _: () = assert!(core::mem::size_of::<MBlockAddressRange>() == HEAP_RANGE_BYTES);

#[unsafe(no_mangle)]
pub static mut mblock_address_space: MBlockAddressRange = MBlockAddressRange {
    begin: 0,
    end: 0,
    padding: [0; 6],
};
#[unsafe(no_mangle)]
pub static mut mblocks_allocated: usize = 0;
#[unsafe(no_mangle)]
pub static mut peak_mblocks_allocated: usize = 0;
#[unsafe(no_mangle)]
pub static mut mpc_misses: usize = 0;

static LOCK: AtomicBool = AtomicBool::new(false);
static mut INITIALIZED: bool = false;

unsafe extern "C" {
    static mut RtsFlags: u8;
    fn mmap(
        address: *mut c_void,
        length: usize,
        protection: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> c_int;
    fn mprotect(address: *mut c_void, length: usize, protection: c_int) -> c_int;
    fn madvise(address: *mut c_void, length: usize, advice: c_int) -> c_int;
    fn barf(format: *const i8, ...) -> !;
    fn sysErrorBelch(format: *const i8, ...);
    fn stg_exit(code: c_int) -> !;
    fn rts_rust_mblock_reset(watermark: usize);
    fn rts_rust_mblock_take(size: usize, limit: usize, fresh: *mut bool) -> usize;
    fn rts_rust_mblock_commit_fresh(size: usize);
    fn rts_rust_mblock_release(address: usize, size: usize) -> bool;
    fn rts_rust_mblock_find(state: *mut *mut c_void, address: usize, first: bool) -> usize;
}

struct MBlockLock;

impl MBlockLock {
    fn acquire() -> Self {
        while LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for MBlockLock {
    fn drop(&mut self) {
        LOCK.store(false, Ordering::Release);
    }
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe {
        (&raw const RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .read()
    }
}

#[inline]
unsafe fn set_flag<T>(offset: usize, value: T) {
    unsafe {
        (&raw mut RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .write(value)
    };
}

// Note [Native megablock reservation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The heap lives in one aligned virtual range. The Linux kernel reserves it
// without physical pages. Each committed megablock gets read/write pages.
// The Rust free-extent index tracks released ranges and iteration order.
// The storage manager serializes each change through LOCK.

unsafe fn reserve_heap() -> (usize, usize) {
    let mut length = unsafe { flag::<u64>(FLAGS_ADDRESS_SPACE) } as usize & !MBLOCK_MASK_VALUE;
    let start = unsafe { flag::<usize>(FLAGS_HEAP_BASE) };
    let hint = if start == 0 { DEFAULT_HEAP_HINT } else { start };
    while length >= MBLOCK_BYTES {
        let Some(request) = length.checked_add(MBLOCK_BYTES) else {
            length -= length / 8;
            length &= !MBLOCK_MASK_VALUE;
            continue;
        };
        let base = unsafe {
            mmap(
                hint as *mut c_void,
                request,
                PROT_NONE,
                MAP_PRIVATE_ANONYMOUS_NORESERVE,
                -1,
                0,
            )
        };
        if base as isize != -1 {
            let raw = base as usize;
            let aligned = (raw + MBLOCK_MASK_VALUE) & !MBLOCK_MASK_VALUE;
            let end = aligned + length;
            if aligned >= MIN_HEAP_ADDRESS {
                let prefix = aligned - raw;
                let suffix = raw + request - end;
                if prefix != 0 {
                    unsafe { munmap(base, prefix) };
                }
                if suffix != 0 {
                    unsafe { munmap(end as *mut c_void, suffix) };
                }
                unsafe { set_flag(FLAGS_ADDRESS_SPACE, length as u64) };
                return (aligned, end);
            }
            unsafe { munmap(base, request) };
        }
        length -= length / 8;
        length &= !MBLOCK_MASK_VALUE;
    }
    unsafe { barf(c"failed to reserve native RTS heap".as_ptr()) }
}

/// Reserve the virtual heap range before storage initialization.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initMBlocks() {
    let _guard = MBlockLock::acquire();
    unsafe {
        if INITIALIZED {
            return;
        }
        let (begin, end) = reserve_heap();
        (&raw mut mblock_address_space).write(MBlockAddressRange {
            begin,
            end,
            padding: [0; 6],
        });
        rts_rust_mblock_reset(begin);
        mblocks_allocated = 0;
        peak_mblocks_allocated = 0;
        INITIALIZED = true;
    }
}

/// Commit `count` consecutive megablocks in the reserved heap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getMBlocks(count: u32) -> *mut c_void {
    let _guard = MBlockLock::acquire();
    unsafe {
        if !INITIALIZED || count == 0 {
            barf(c"getMBlocks: storage is not initialized".as_ptr());
        }
        let Some(size) = (count as usize).checked_mul(MBLOCK_BYTES) else {
            barf(c"getMBlocks: size overflow".as_ptr());
        };
        let mut fresh = false;
        let end = (&raw const mblock_address_space).read().end;
        let address = rts_rust_mblock_take(size, end, &raw mut fresh);
        if address == 0 || mprotect(address as *mut c_void, size, PROT_READ_WRITE) != 0 {
            sysErrorBelch(c"getMBlocks: unable to commit memory".as_ptr());
            stg_exit(251);
        }
        if fresh {
            rts_rust_mblock_commit_fresh(size);
        }
        mblocks_allocated += count as usize;
        peak_mblocks_allocated = peak_mblocks_allocated.max(mblocks_allocated);
        address as *mut c_void
    }
}

/// Commit one megablock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getMBlock() -> *mut c_void {
    unsafe { getMBlocks(1) }
}

/// Commit megablocks for a native capability. NUMA binding is deferred.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getMBlocksOnNode(_node: u32, count: u32) -> *mut c_void {
    unsafe { getMBlocks(count) }
}

/// Commit one megablock for a native capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getMBlockOnNode(node: u32) -> *mut c_void {
    unsafe { getMBlocksOnNode(node, 1) }
}

/// Decommit a whole megablock range and make it reusable.
///
/// # Safety
///
/// `address` and `count` must identify a live range returned by getMBlocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeMBlocks(address: *mut c_void, count: u32) {
    let _guard = MBlockLock::acquire();
    unsafe {
        let Some(size) = (count as usize).checked_mul(MBLOCK_BYTES) else {
            barf(c"freeMBlocks: size overflow".as_ptr());
        };
        if size == 0 || (address as usize & MBLOCK_MASK_VALUE) != 0 {
            barf(c"freeMBlocks: invalid range".as_ptr());
        }
        if madvise(address, size, MADV_DONTNEED) != 0
            || mprotect(address, size, PROT_NONE) != 0
            || !rts_rust_mblock_release(address as usize, size)
        {
            barf(c"freeMBlocks: invalid range".as_ptr());
        }
        mblocks_allocated -= count as usize;
    }
}

/// Memory was returned to Linux when freeMBlocks decommitted each range.
#[unsafe(no_mangle)]
pub extern "C" fn releaseFreeMemory() {}

/// Release the reserved virtual heap and its free-extent index.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeAllMBlocks() {
    let _guard = MBlockLock::acquire();
    unsafe {
        if !INITIALIZED {
            return;
        }
        let range = (&raw const mblock_address_space).read();
        if munmap(range.begin as *mut c_void, range.end - range.begin) != 0 {
            sysErrorBelch(c"freeAllMBlocks: unable to release heap".as_ptr());
        }
        rts_rust_mblock_reset(0);
        (&raw mut mblock_address_space).write(MBlockAddressRange {
            begin: usize::MAX,
            end: usize::MAX,
            padding: [0; 6],
        });
        mblocks_allocated = 0;
        INITIALIZED = false;
    }
}

/// Return the first committed megablock in address order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getFirstMBlock(state: *mut *mut c_void) -> *mut c_void {
    let _guard = MBlockLock::acquire();
    unsafe {
        if !INITIALIZED {
            return null_mut();
        }
        let begin = (&raw const mblock_address_space).read().begin;
        rts_rust_mblock_find(state, begin, true) as *mut c_void
    }
}

/// Return the next committed megablock in address order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getNextMBlock(state: *mut *mut c_void, block: *mut c_void) -> *mut c_void {
    let _guard = MBlockLock::acquire();
    unsafe {
        if !INITIALIZED {
            return null_mut();
        }
        rts_rust_mblock_find(state, block as usize + MBLOCK_BYTES, false) as *mut c_void
    }
}
