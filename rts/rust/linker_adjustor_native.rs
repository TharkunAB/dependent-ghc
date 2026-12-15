#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::mem::{align_of, size_of};
use core::ptr::{self, null_mut};

include!(env!("LINKER_ADJUSTOR_LAYOUT_RS"));

const MAGIC: u64 = 0xddeeffaabbcc0011;
const CODE_ALIGN: usize = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AdjustorContext {
    hptr: *mut c_void,
    wptr: *mut c_void,
}

#[repr(C)]
pub struct AdjustorTemplate {
    code_start: *const u8,
    code_end: *const u8,
    context_ptr: *const *const AdjustorContext,
}

#[repr(C, align(8))]
struct NativeMutex([u8; MUTEX_BYTES]);

#[repr(C)]
pub struct Pool {
    template: *const AdjustorTemplate,
    code_size: usize,
    context_offset: usize,
    slots: usize,
    free_list: *mut Chunk,
    lock: NativeMutex,
}

#[repr(C)]
struct Chunk {
    first_free: usize,
    owner: *mut Pool,
    free_list_next: *mut Chunk,
    page: *mut ExecPage,
    bitmap: *mut u8,
    contexts: *mut AdjustorContext,
}

#[repr(C)]
struct ExecPage {
    magic: u64,
    owner: *mut Chunk,
    code: [u8; 0],
}

const _: () = {
    assert!(size_of::<AdjustorContext>() == ADJUSTOR_CONTEXT_BYTES);
    assert!(size_of::<AdjustorTemplate>() == ADJUSTOR_TEMPLATE_BYTES);
    assert!(size_of::<NativeMutex>() == MUTEX_BYTES);
    assert!(align_of::<NativeMutex>() == MUTEX_ALIGN);
    assert!(size_of::<ExecPage>() == 16);
};

unsafe extern "C" {
    static RtsFlags: u8;
    fn getPageSize() -> usize;
    fn allocateExecPage() -> *mut c_void;
    fn freezeExecPage(page: *mut c_void);
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn pthread_mutex_init(mutex: *mut c_void, attrs: *const c_void) -> c_int;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
}

#[unsafe(no_mangle)]
pub static mut mmap_32bit_base: *mut c_void = LINKER_DEFAULT_BASE as *mut c_void;

/// Apply the native linker memory-base override from RTS flags.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initLinkerMMap() {
    unsafe {
        let configured = (&raw const RtsFlags)
            .add(FLAGS_LINKER_MEM_BASE)
            .cast::<usize>()
            .read_unaligned();
        if configured != 0 {
            mmap_32bit_base = configured as *mut c_void;
        }
    }
}

unsafe fn lock(pool: *mut Pool) {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_lock((&raw mut (*pool).lock).cast()) } != 0 {
        unsafe { barf(c"adjustor pool lock failed".as_ptr()) };
    }
    #[cfg(not(ghc_rts_threaded))]
    let _ = pool;
}

unsafe fn unlock(pool: *mut Pool) {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut (*pool).lock).cast()) } != 0 {
        unsafe { barf(c"adjustor pool unlock failed".as_ptr()) };
    }
    #[cfg(not(ghc_rts_threaded))]
    let _ = pool;
}

fn round_up(value: usize, align: usize) -> usize {
    value.div_ceil(align) * align
}

unsafe fn allocated(chunk: *mut Chunk, slot: usize) -> bool {
    unsafe { *(*chunk).bitmap.add(slot / 8) & (1 << (slot % 8)) != 0 }
}

unsafe fn set_allocated(chunk: *mut Chunk, slot: usize, value: bool) {
    unsafe {
        let byte = &mut *(*chunk).bitmap.add(slot / 8);
        let mask = 1 << (slot % 8);
        if value {
            *byte |= mask;
        } else {
            *byte &= !mask;
        }
    }
}

unsafe fn malloc(bytes: usize, name: &'static core::ffi::CStr) -> *mut u8 {
    let result = unsafe { stgMallocBytes(bytes, name.as_ptr()) }.cast::<u8>();
    if result.is_null() {
        unsafe { barf(c"adjustor allocation failed".as_ptr()) };
    }
    result
}

// Note [Adjustor page and context ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The executable page holds code and a pointer to its owning chunk. The
// chunk holds writable contexts and a bitmap. Keep both objects for the
// pool lifetime so a freed slot can be reused without changing code pages.
unsafe fn new_chunk(pool: *mut Pool) -> *mut Chunk {
    unsafe {
        let page = allocateExecPage().cast::<ExecPage>();
        if page.is_null() {
            barf(c"adjustor executable page allocation failed".as_ptr());
        }
        let chunk = malloc(size_of::<Chunk>(), c"adjustor chunk").cast::<Chunk>();
        let bitmap_bytes = (*pool).slots.div_ceil(8);
        let bitmap = malloc(bitmap_bytes, c"adjustor bitmap");
        let contexts = malloc(
            (*pool).slots * size_of::<AdjustorContext>(),
            c"adjustor contexts",
        )
        .cast::<AdjustorContext>();
        ptr::write_bytes(bitmap, 0, bitmap_bytes);
        ptr::write_bytes(contexts, 0, (*pool).slots);
        chunk.write(Chunk {
            first_free: 0,
            owner: pool,
            free_list_next: null_mut(),
            page,
            bitmap,
            contexts,
        });
        (*page).magic = MAGIC;
        (*page).owner = chunk;
        let template = &*(*pool).template;
        for index in 0..(*pool).slots {
            let code = (*page).code.as_mut_ptr().add(index * (*pool).code_size);
            ptr::copy_nonoverlapping(template.code_start, code, (*pool).code_size);
            code.add((*pool).context_offset)
                .cast::<*const AdjustorContext>()
                .write(contexts.add(index));
        }
        freezeExecPage(page.cast());
        chunk
    }
}

/// Make a native adjustor pool from code and context-pointer templates.
///
/// # Safety
///
/// The template must remain live and must contain a context pointer inside
/// its code range.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn new_adjustor_pool_from_template(
    template: *const AdjustorTemplate,
) -> *mut Pool {
    unsafe {
        if template.is_null() {
            barf(c"null adjustor template".as_ptr());
        }
        let start = (*template).code_start.addr();
        let end = (*template).code_end.addr();
        let context = (*template).context_ptr.addr();
        if start == 0
            || end <= start
            || context < start
            || context + size_of::<usize>() > end
            || (context - start) % align_of::<usize>() != 0
            || (end - start) % align_of::<usize>() != 0
        {
            barf(c"invalid adjustor template".as_ptr());
        }
        let code_size = end - start;
        if code_size == 0 {
            barf(c"empty adjustor template".as_ptr());
        }
        let page_size = getPageSize();
        let code_stride = round_up(code_size, CODE_ALIGN);
        if !page_size.is_power_of_two()
            || page_size <= size_of::<ExecPage>()
            || code_stride == 0
            || code_stride > page_size - size_of::<ExecPage>()
        {
            barf(c"adjustor template exceeds executable page".as_ptr());
        }
        let pool = malloc(size_of::<Pool>(), c"adjustor pool").cast::<Pool>();
        pool.write(Pool {
            template,
            code_size,
            context_offset: context - start,
            slots: (page_size - round_up(size_of::<ExecPage>(), CODE_ALIGN)) / code_stride,
            free_list: null_mut(),
            lock: NativeMutex([0; MUTEX_BYTES]),
        });
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_init((&raw mut (*pool).lock).cast(), ptr::null()) != 0 {
            barf(c"adjustor pool mutex initialization failed".as_ptr());
        }
        pool
    }
}

/// Claim an executable adjustor slot and copy its writable context.
///
/// # Safety
///
/// `pool` must be a live pool and `context` must point to an adjustor context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc_adjustor(
    pool: *mut Pool,
    context: *const AdjustorContext,
) -> *mut c_void {
    unsafe {
        if pool.is_null() || context.is_null() {
            barf(c"invalid adjustor allocation arguments".as_ptr());
        }
        lock(pool);
        if (*pool).free_list.is_null() {
            (*pool).free_list = new_chunk(pool);
        }
        let chunk = (*pool).free_list;
        let slot = (*chunk).first_free;
        if slot >= (*pool).slots || allocated(chunk, slot) {
            barf(c"invalid adjustor free list".as_ptr());
        }
        set_allocated(chunk, slot, true);
        let mut next = slot + 1;
        while next < (*pool).slots && allocated(chunk, next) {
            next += 1;
        }
        (*chunk).first_free = next;
        if next == (*pool).slots {
            (*pool).free_list = (*chunk).free_list_next;
            (*chunk).free_list_next = null_mut();
        }
        (*chunk).contexts.add(slot).write(context.read());
        let code = (*(*chunk).page)
            .code
            .as_mut_ptr()
            .add(slot * (*pool).code_size);
        unlock(pool);
        code.cast()
    }
}

/// Return an adjustor slot and copy out its context.
///
/// # Safety
///
/// `adjustor` must be a live pointer returned by `alloc_adjustor`, and
/// `context` must point to writable adjustor-context storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_adjustor(adjustor: *mut c_void, context: *mut AdjustorContext) {
    unsafe {
        if adjustor.is_null() || context.is_null() {
            barf(c"invalid adjustor release arguments".as_ptr());
        }
        let page_size = getPageSize();
        let page = ((adjustor.addr()) & !(page_size - 1)) as *mut ExecPage;
        if (*page).magic != MAGIC {
            barf(c"free_adjustor was passed an invalid adjustor".as_ptr());
        }
        let chunk = (*page).owner;
        let pool = (*chunk).owner;
        let code = (*page).code.as_ptr().addr();
        let offset = adjustor.addr().wrapping_sub(code);
        let code_size = (*pool).code_size;
        if code_size == 0 {
            barf(c"invalid adjustor pool".as_ptr());
        }
        if offset % code_size != 0 || offset / code_size >= (*pool).slots {
            barf(c"free_adjustor was passed an invalid slot".as_ptr());
        }
        let slot = offset / code_size;
        lock(pool);
        if !allocated(chunk, slot) {
            barf(c"free_adjustor was passed a free slot".as_ptr());
        }
        set_allocated(chunk, slot, false);
        if (*chunk).first_free == (*pool).slots {
            (*chunk).free_list_next = (*pool).free_list;
            (*pool).free_list = chunk;
        }
        if slot < (*chunk).first_free {
            (*chunk).first_free = slot;
        }
        context.write((*chunk).contexts.add(slot).read());
        (*chunk).contexts.add(slot).write(AdjustorContext {
            hptr: null_mut(),
            wptr: null_mut(),
        });
        unlock(pool);
    }
}
