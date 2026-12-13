use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr::null_mut;

#[repr(C)]
struct Allocation {
    next: *mut Allocation,
    size: usize,
}

struct Arena {
    allocations: *mut Allocation,
}

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
}

// Note [Host-backed native arenas]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep each allocation until arenaFree. The host allocator supplies the
// alignment required by the native RTS. These allocations use no RTS blocks,
// so arenaBlocks reports zero to GC block accounting.

#[unsafe(no_mangle)]
unsafe extern "C" fn newArena() -> *mut Arena {
    unsafe {
        let arena = stgMallocBytes(size_of::<Arena>(), c"newArena".as_ptr()).cast::<Arena>();
        arena.write(Arena {
            allocations: null_mut(),
        });
        arena
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn arenaAlloc(arena: *mut Arena, size: usize) -> *mut c_void {
    let Some(total) = size.checked_add(size_of::<Allocation>()) else {
        unsafe { barf(c"arenaAlloc: size overflow".as_ptr()) }
    };
    unsafe {
        let allocation = stgMallocBytes(total, c"arenaAlloc".as_ptr()).cast::<Allocation>();
        allocation.write(Allocation {
            next: (*arena).allocations,
            size,
        });
        (*arena).allocations = allocation;
        allocation.add(1).cast()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn arenaFree(arena: *mut Arena) {
    unsafe {
        let mut allocation = (*arena).allocations;
        while !allocation.is_null() {
            let next = (*allocation).next;
            stgFree(allocation.cast());
            allocation = next;
        }
        stgFree(arena.cast());
    }
}

#[unsafe(no_mangle)]
extern "C" fn arenaBlocks() -> usize {
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn checkPtrInArena(ptr: *const c_void, arena: *const Arena) {
    unsafe {
        let mut allocation = (*arena).allocations;
        while !allocation.is_null() {
            let start = allocation.add(1).addr();
            let end = start + (*allocation).size;
            if ptr.addr() >= start && ptr.addr() < end {
                return;
            }
            allocation = (*allocation).next;
        }
        barf(c"Location %p is not in arena %p".as_ptr(), ptr, arena);
    }
}
