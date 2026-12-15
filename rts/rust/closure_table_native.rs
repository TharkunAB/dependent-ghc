#![no_std]

use core::ffi::{c_int, c_void};
use core::mem::size_of;
use core::ptr;

include!(env!("CLOSURE_TABLE_NATIVE_LAYOUT_RS"));

#[repr(C)]
struct ClosureTable {
    arr: *mut u8,
    free: *mut u8,
    free_hd: c_int,
    elems: c_int,
    capacity: c_int,
    compact: c_int,
}

const _: () = {
    assert!(core::mem::offset_of!(ClosureTable, arr) == TABLE_ARR);
    assert!(core::mem::offset_of!(ClosureTable, free) == TABLE_FREE);
    assert!(core::mem::offset_of!(ClosureTable, free_hd) == TABLE_FREE_HD);
    assert!(core::mem::offset_of!(ClosureTable, elems) == TABLE_ELEMS);
    assert!(core::mem::offset_of!(ClosureTable, capacity) == TABLE_CAPACITY);
    assert!(core::mem::offset_of!(ClosureTable, compact) == TABLE_COMPACT);
    assert!(ARRAY_PAYLOAD == BYTES_PAYLOAD + size_of::<usize>());
};

unsafe extern "C" {
    static stg_CLOSURE_TABLE_NULL_closure: u8;
    #[cfg(ghc_rts_profiling)]
    static CCS_SYSTEM: u8;
    fn ghc_rust_closure_table_init(table: *mut ClosureTable, mode: c_int, sentinel: *mut c_void);
    fn ghc_rust_closure_table_mark(
        table: *mut ClosureTable,
        evac: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
        user: *mut c_void,
    );
    fn ghc_rust_closure_table_grow(
        table: *mut ClosureTable,
        cap: *mut c_void,
        capacity: c_int,
        ccs: *mut c_void,
        slots_offset: usize,
        links_offset: usize,
    ) -> bool;
    fn ghc_rust_closure_table_insert(
        table: *mut ClosureTable,
        value: *mut c_void,
        slot: *mut *mut c_void,
        card: *mut u8,
        info_slot: *mut *const c_void,
        next_free: c_int,
    ) -> c_int;
    #[cfg(ghc_rts_debug)]
    fn ghc_rust_closure_table_insert_debug(
        table: *mut ClosureTable,
        value: *mut c_void,
        slot: *mut *mut c_void,
        card: *mut u8,
        info_slot: *mut *const c_void,
        free_link: *mut c_int,
    ) -> c_int;
    fn ghc_rust_closure_table_remove_sparse(
        table: *mut ClosureTable,
        cap: *mut c_void,
        index: c_int,
        slots_offset: usize,
    );
    fn ghc_rust_closure_table_remove_compact(
        table: *mut ClosureTable,
        cap: *mut c_void,
        index: c_int,
        from: *mut c_int,
        to: *mut c_int,
        slots_offset: usize,
    );
}

#[inline]
unsafe fn free_link(table: *mut ClosureTable, index: c_int) -> *mut c_int {
    unsafe {
        (*table)
            .free
            .add(BYTES_PAYLOAD)
            .cast::<c_int>()
            .add(index as usize)
    }
}

/// Initialize a table with the static null-closure sentinel.
///
/// # Safety
///
/// `table` must be a live, exclusively owned closure table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initClosureTable(table: *mut ClosureTable, mode: c_int) {
    unsafe {
        ghc_rust_closure_table_init(
            table,
            mode,
            ptr::addr_of!(stg_CLOSURE_TABLE_NULL_closure)
                .cast_mut()
                .cast(),
        );
    }
}

/// Visit the table's two GC roots.
///
/// # Safety
///
/// `table` must stay live while `evac` runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markClosureTable(
    evac: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
    user: *mut c_void,
    table: *mut ClosureTable,
) {
    unsafe { ghc_rust_closure_table_mark(table, evac, user) }
}

/// Grow the table and preserve its slots and free list.
///
/// # Safety
///
/// `cap` must own `table`. `capacity` must be larger than its current capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn enlargeClosureTable(
    cap: *mut c_void,
    table: *mut ClosureTable,
    capacity: c_int,
) -> bool {
    #[cfg(ghc_rts_profiling)]
    let ccs = ptr::addr_of!(CCS_SYSTEM).cast_mut().cast();
    #[cfg(not(ghc_rts_profiling))]
    let ccs = ptr::null_mut();
    unsafe { ghc_rust_closure_table_grow(table, cap, capacity, ccs, ARRAY_PAYLOAD, BYTES_PAYLOAD) }
}

/// Insert a closure into the first free slot.
///
/// # Safety
///
/// `table` must have a free slot and be owned by `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn insertClosureTable(
    _cap: *mut c_void,
    table: *mut ClosureTable,
    value: *mut c_void,
) -> c_int {
    unsafe {
        let index = (*table).free_hd;
        let slots = (*table).arr.add(ARRAY_PAYLOAD).cast::<*mut c_void>();
        let card = slots
            .add((*table).capacity as usize)
            .cast::<u8>()
            .add((index as usize) >> CARD_BITS);
        let info = (*table).arr.add(ARRAY_INFO).cast::<*const c_void>();
        let link = free_link(table, index);
        #[cfg(ghc_rts_debug)]
        return ghc_rust_closure_table_insert_debug(
            table,
            value,
            slots.add(index as usize),
            card,
            info,
            link,
        );
        #[cfg(not(ghc_rts_debug))]
        return ghc_rust_closure_table_insert(
            table,
            value,
            slots.add(index as usize),
            card,
            info,
            link.read(),
        );
    }
}

/// Remove a stable-index table entry.
///
/// # Safety
///
/// `cap` must own `table`, and `index` must name an occupied slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn removeClosureTable(
    cap: *mut c_void,
    table: *mut ClosureTable,
    index: c_int,
) {
    unsafe { ghc_rust_closure_table_remove_sparse(table, cap, index, ARRAY_PAYLOAD) }
}

/// Remove a compact table entry and report the index move.
///
/// # Safety
///
/// `cap` must own `table`, and `index` must name an occupied slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn removeCompactClosureTable(
    cap: *mut c_void,
    table: *mut ClosureTable,
    index: c_int,
    from: *mut c_int,
    to: *mut c_int,
) {
    unsafe { ghc_rust_closure_table_remove_compact(table, cap, index, from, to, ARRAY_PAYLOAD) }
}
