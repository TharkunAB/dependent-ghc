use core::ffi::{c_char, c_int, c_void};

use crate::hash_chain;
use crate::hash_insert::{self, Hash, Table};
use crate::hash_walk;

type Compare = unsafe extern "C" fn(usize, usize) -> c_int;
type Free = unsafe extern "C" fn(*mut c_void);
type Map = unsafe extern "C" fn(*mut c_void, usize, *const c_void);
type MapKeys = unsafe extern "C" fn(*mut c_void, *mut usize, *const c_void);
type Iter = unsafe extern "C" fn(*mut c_void, usize, *const c_void) -> bool;

#[unsafe(no_mangle)]
extern "C" fn allocHashTable() -> *mut Table {
    hash_insert::ghc_rust_hash_alloc()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn freeHashTable(table: *mut Table, free: Option<Free>) {
    unsafe { hash_insert::ghc_rust_hash_free(table, free) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn keyCountHashTable(table: *const Table) -> c_int {
    unsafe { hash_insert::ghc_rust_hash_count(table) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hashWord(table: *const Table, key: usize) -> c_int {
    unsafe { hash_insert::ghc_rust_hash_word(table, key) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hashBuffer(table: *const Table, buf: *const c_void, len: usize) -> c_int {
    unsafe { hash_insert::ghc_rust_hash_buffer(table, buf, len) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hashStr(table: *const Table, key: usize) -> c_int {
    unsafe { hash_insert::ghc_rust_hash_str(table, key) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn insertHashTable(table: *mut Table, key: usize, value: *const c_void) {
    unsafe { hash_insert::ghc_rust_hash_insert_word(table, key, value) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn insertStrHashTable(
    table: *mut Table,
    key: *const c_char,
    value: *const c_void,
) {
    unsafe { hash_insert::ghc_rust_hash_insert_str(table, key as usize, value) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn insertHashTable_(
    table: *mut Table,
    key: usize,
    value: *const c_void,
    hash: Hash,
) {
    unsafe { hash_insert::ghc_rust_hash_insert_custom(table, key, value, hash) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lookupHashTable(table: *mut Table, key: usize) -> *mut c_void {
    unsafe { hash_chain::ghc_rust_hash_lookup_word(table, key).cast_mut() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lookupStrHashTable(table: *mut Table, key: *const c_char) -> *mut c_void {
    unsafe { hash_chain::ghc_rust_hash_lookup_str(table, key as usize).cast_mut() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lookupHashTable_(
    table: *mut Table,
    key: usize,
    hash: Hash,
    compare: Compare,
) -> *mut c_void {
    unsafe { hash_chain::ghc_rust_hash_lookup_custom(table, key, hash, Some(compare)).cast_mut() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn removeHashTable(
    table: *mut Table,
    key: usize,
    value: *const c_void,
) -> *mut c_void {
    unsafe { hash_chain::ghc_rust_hash_remove_word(table, key, value).cast_mut() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn removeStrHashTable(
    table: *mut Table,
    key: *const c_char,
    value: *const c_void,
) -> *mut c_void {
    unsafe { hash_chain::ghc_rust_hash_remove_str(table, key as usize, value).cast_mut() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn removeHashTable_(
    table: *mut Table,
    key: usize,
    value: *const c_void,
    hash: Hash,
    compare: Compare,
) -> *mut c_void {
    unsafe {
        hash_chain::ghc_rust_hash_remove_custom(table, key, value, hash, Some(compare)).cast_mut()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn keysHashTable(table: *mut Table, keys: *mut usize, capacity: c_int) -> c_int {
    unsafe { hash_walk::ghc_rust_hash_keys(table, keys, capacity) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mapHashTable(table: *mut Table, context: *mut c_void, visit: Map) {
    unsafe { hash_walk::ghc_rust_hash_map(table, context, Some(visit)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mapHashTableKeys(table: *mut Table, context: *mut c_void, visit: MapKeys) {
    unsafe { hash_walk::ghc_rust_hash_map_keys(table, context, Some(visit)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iterHashTable(table: *mut Table, context: *mut c_void, visit: Iter) {
    unsafe { hash_walk::ghc_rust_hash_iter(table, context, Some(visit)) }
}
