#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;
#[cfg(not(ghc_rts_profiling))]
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("STABLE_NAME_NATIVE_LAYOUT_RS"));

const _: () = assert!(SN_ENTRY_BYTES == 3 * core::mem::size_of::<usize>());
const _: () = assert!(SN_ADDR == 0 && SN_OLD == 8 && SN_OBJ == 16);
const _: () = assert!(MUTEX_BYTES == 40 && MUTEX_ALIGN == 8);

#[repr(C, align(8))]
pub struct NativeMutex([u8; MUTEX_BYTES]);

#[unsafe(no_mangle)]
pub static mut stable_name_table: *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut SNT_size: u32 = 0;
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub static mut stable_name_mutex: NativeMutex = NativeMutex([0; MUTEX_BYTES]);

static mut FREE: *mut u8 = null_mut();
static mut ADDRESS_HASH: *mut c_void = null_mut();

unsafe extern "C" {
    fn allocHashTable() -> *mut c_void;
    fn freeHashTable(table: *mut c_void, callback: *const c_void);
    fn lookupHashTable(table: *mut c_void, key: usize) -> *mut c_void;
    fn isAlive(closure: *mut c_void) -> *mut c_void;
    #[cfg(not(ghc_rts_profiling))]
    static stg_STABLE_NAME_info: u8;
    #[cfg(not(ghc_rts_profiling))]
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    fn ghc_rust_stable_name_key(
        closure: *mut c_void,
        info_type_offset: isize,
        indirectee_offset: usize,
    ) -> *mut c_void;
    fn ghc_rust_init_stable_name_table(table: *mut *mut u8, head: *mut *mut u8, count: usize);
    fn ghc_rust_grow_stable_name_table(table: *mut *mut u8, head: *mut *mut u8, count: usize);
    fn ghc_rust_exit_stable_name_table(table: *mut *mut u8);
    fn ghc_rust_reserve_stable_name(
        table: *mut u8,
        head: *mut *mut u8,
        hash: *mut c_void,
        address: *mut c_void,
    ) -> usize;
    fn ghc_rust_free_stable_name(entry: *mut u8, head: *mut *mut u8, hash: *mut c_void);
    fn ghc_rust_remember_stable_names(table: *mut u8, count: usize);
    fn ghc_rust_thread_stable_names(
        table: *mut u8,
        count: usize,
        evac: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
        user: *mut c_void,
    );
    fn ghc_rust_gc_stable_name_table(
        table: *mut u8,
        count: usize,
        free: *mut *mut u8,
        hash: *mut c_void,
        is_alive: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        trace_dead_name: *const c_void,
        trace_dead_pointee: *const c_void,
    );
    fn ghc_rust_sweep_stable_names(
        table: *mut u8,
        count: usize,
        free: *mut *mut u8,
        hash: *mut c_void,
        is_alive: unsafe extern "C" fn(*mut c_void) -> bool,
    );
    fn ghc_rust_update_stable_names(
        table: *mut u8,
        count: usize,
        hash: *mut *mut c_void,
        full: bool,
    );
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_init(mutex: *mut c_void, attributes: *const c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
}

// Note [Stable-name table ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Slot zero is unused. A free slot stores the next free slot in `addr`.
// The hash maps an untagged closure address to a slot index. The stable-name
// mutex protects lookup, growth, and collection from concurrent updates.

/// Initialize the stable-name table once.
///
/// # Safety
///
/// Call this during RTS startup before worker threads use stable names.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initStableNameTable() {
    unsafe {
        if SNT_size != 0 {
            return;
        }
        SNT_size = 64;
        ghc_rust_init_stable_name_table(&raw mut stable_name_table, &raw mut FREE, 64);
        ADDRESS_HASH = allocHashTable();
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_init((&raw mut stable_name_mutex).cast(), core::ptr::null()) != 0 {
            barf(c"stable-name mutex initialization failed".as_ptr());
        }
    }
}

/// Lock the stable-name table and initialize it when necessary.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stableNameLock() {
    unsafe {
        initStableNameTable();
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_lock((&raw mut stable_name_mutex).cast()) != 0 {
            barf(c"stable-name mutex lock failed".as_ptr());
        }
    }
}

/// Unlock the stable-name table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stableNameUnlock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut stable_name_mutex).cast()) } != 0 {
        unsafe { barf(c"stable-name mutex unlock failed".as_ptr()) };
    }
}

/// Release the stable-name table at RTS shutdown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitStableNameTable() {
    unsafe {
        if SNT_size == 0 {
            return;
        }
        if !ADDRESS_HASH.is_null() {
            freeHashTable(ADDRESS_HASH, core::ptr::null());
            ADDRESS_HASH = null_mut();
        }
        ghc_rust_exit_stable_name_table(&raw mut stable_name_table);
        FREE = null_mut();
        SNT_size = 0;
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_destroy((&raw mut stable_name_mutex).cast()) != 0 {
            barf(c"stable-name mutex destruction failed".as_ptr());
        }
    }
}

/// Reuse an entry whose StableName object has died.
///
/// # Safety
///
/// The caller holds the stable-name lock and `entry` has no name object.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeSnEntry(entry: *mut u8) {
    unsafe { ghc_rust_free_stable_name(entry, &raw mut FREE, ADDRESS_HASH) }
}

/// Return the slot index for a closure, allocating one if necessary.
///
/// # Safety
///
/// `closure` is a live Haskell closure. The RTS heap and hash API are ready.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lookupStableName(closure: *mut c_void) -> usize {
    unsafe {
        stableNameLock();
        if FREE.is_null() {
            let old_size = SNT_size as usize;
            ghc_rust_grow_stable_name_table(&raw mut stable_name_table, &raw mut FREE, old_size);
            SNT_size = (old_size * 2) as u32;
        }
        let address = ghc_rust_stable_name_key(closure, -(INFO_TYPE_BACK as isize), INDIRECTEE)
            .map_addr(|value| value & !7);
        let cached = lookupHashTable(ADDRESS_HASH, address.addr());
        let index = if cached.is_null() {
            ghc_rust_reserve_stable_name(stable_name_table, &raw mut FREE, ADDRESS_HASH, address)
        } else {
            cached.addr()
        };
        stableNameUnlock();
        index
    }
}

/// Save pointee addresses before collection moves them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rememberOldStableNameAddresses() {
    unsafe { ghc_rust_remember_stable_names(stable_name_table, SNT_size as usize) }
}

/// Visit each stable-name root during compaction.
///
/// # Safety
///
/// `evac` must update each supplied root according to GC rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn threadStableNameTable(
    evac: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
    user: *mut c_void,
) {
    unsafe { ghc_rust_thread_stable_names(stable_name_table, SNT_size as usize, evac, user) }
}

/// Remove dead stable names and update moved pointees after collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gcStableNameTable() {
    unsafe {
        stableNameLock();
        ghc_rust_gc_stable_name_table(
            stable_name_table,
            SNT_size as usize,
            &raw mut FREE,
            ADDRESS_HASH,
            isAlive,
            core::ptr::null(),
            core::ptr::null(),
        );
        stableNameUnlock();
    }
}

/// Sweep names against a nonmoving heap snapshot while holding the table lock.
///
/// # Safety
///
/// `is_alive` must accept every closure in the stable-name table and remain
/// valid until the sweep finishes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_sweep_stable_name_table_with(
    is_alive: unsafe extern "C" fn(*mut c_void) -> bool,
) {
    unsafe {
        stableNameLock();
        ghc_rust_sweep_stable_names(
            stable_name_table,
            SNT_size as usize,
            &raw mut FREE,
            ADDRESS_HASH,
            is_alive,
        );
        stableNameUnlock();
    }
}

/// Refresh the address hash after collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateStableNameTable(full: bool) {
    unsafe {
        ghc_rust_update_stable_names(
            stable_name_table,
            SNT_size as usize,
            &raw mut ADDRESS_HASH,
            full,
        )
    }
}

/// Create or reuse the StableName closure for a table entry.
///
/// # Safety
///
/// `cap` owns the current nursery. `object` is a live Haskell closure.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_make_stable_name(cap: *mut u8, object: *mut u8) -> *mut u8 {
    unsafe {
        let index = lookupStableName(object.cast());
        let entry = stable_name_table.add(index * SN_ENTRY_BYTES);
        let slot = AtomicPtr::<u8>::from_ptr(entry.add(SN_OBJ).cast());
        let cached = slot.load(Ordering::Acquire);
        if !cached.is_null() {
            return cached;
        }
        let name = allocate(cap, STABLE_NAME_WORDS);
        name.cast::<*const u8>()
            .write((&raw const stg_STABLE_NAME_info).cast());
        name.add(STABLE_NAME_INDEX).cast::<usize>().write(index);
        slot.store(name, Ordering::Release);
        name
    }
}

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    ".hidden ghc_rust_make_stable_name",
    r#"
    .text
    .globl stg_makeStableNamezh
    .type stg_makeStableNamezh, @function
stg_makeStableNamezh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_constructor_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lmake_stable_name_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call ghc_rust_make_stable_name@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lmake_stable_name_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lmake_stable_name_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_makeStableNamezh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_makeStableNamezh, .-stg_makeStableNamezh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lmake_stable_name_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11
"#,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
