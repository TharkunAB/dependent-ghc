#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr::{self, null_mut};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};

include!(env!("IPE_NATIVE_LAYOUT_RS"));

const MAGIC: u64 = 0x4950450049504500;

#[repr(C)]
#[derive(Clone, Copy)]
struct IpeBufferEntry {
    table_name: u32,
    closure_desc: u32,
    ty_desc: u32,
    label: u32,
    src_file: u32,
    src_span: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InfoProv {
    info_prov_id: u64,
    table_name: *const c_char,
    closure_desc: u32,
    ty_desc: *const c_char,
    label: *const c_char,
    unit_id: *const c_char,
    module: *const c_char,
    src_file: *const c_char,
    src_span: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InfoProvEnt {
    info: *const c_void,
    prov: InfoProv,
}

#[repr(C)]
pub struct IpeBufferListNode {
    next: *mut IpeBufferListNode,
    node_id: u32,
    compressed: usize,
    count: usize,
    tables: *const *const c_void,
    entries_block: *const u8,
    entries_size: usize,
    string_table_block: *const u8,
    string_table_size: usize,
    unit_id: u32,
    module_name: u32,
}

#[repr(C)]
struct OwnedNode {
    next: *mut OwnedNode,
    node_id: u32,
    compressed: bool,
    count: usize,
    tables: *mut *const c_void,
    entries: *mut u8,
    entries_size: usize,
    strings: *mut u8,
    strings_size: usize,
    unit_id: u32,
    module_name: u32,
    valid: bool,
}

const _: () = {
    assert!(size_of::<IpeBufferEntry>() == IPE_ENTRY_BYTES);
    assert!(offset_of!(IpeBufferEntry, table_name) == IPE_ENTRY_TABLE_NAME);
    assert!(offset_of!(IpeBufferEntry, closure_desc) == IPE_ENTRY_CLOSURE_DESC);
    assert!(offset_of!(IpeBufferEntry, ty_desc) == IPE_ENTRY_TY_DESC);
    assert!(offset_of!(IpeBufferEntry, label) == IPE_ENTRY_LABEL);
    assert!(offset_of!(IpeBufferEntry, src_file) == IPE_ENTRY_SRC_FILE);
    assert!(offset_of!(IpeBufferEntry, src_span) == IPE_ENTRY_SRC_SPAN);
    assert!(size_of::<IpeBufferListNode>() == IPE_NODE_BYTES);
    assert!(offset_of!(IpeBufferListNode, next) == IPE_NODE_NEXT);
    assert!(offset_of!(IpeBufferListNode, node_id) == IPE_NODE_ID);
    assert!(offset_of!(IpeBufferListNode, compressed) == IPE_NODE_COMPRESSED);
    assert!(offset_of!(IpeBufferListNode, count) == IPE_NODE_COUNT);
    assert!(offset_of!(IpeBufferListNode, tables) == IPE_NODE_TABLES);
    assert!(offset_of!(IpeBufferListNode, entries_block) == IPE_NODE_ENTRIES);
    assert!(offset_of!(IpeBufferListNode, entries_size) == IPE_NODE_ENTRIES_SIZE);
    assert!(offset_of!(IpeBufferListNode, string_table_block) == IPE_NODE_STRINGS);
    assert!(offset_of!(IpeBufferListNode, string_table_size) == IPE_NODE_STRINGS_SIZE);
    assert!(offset_of!(IpeBufferListNode, unit_id) == IPE_NODE_UNIT);
    assert!(offset_of!(IpeBufferListNode, module_name) == IPE_NODE_MODULE);
    assert!(size_of::<InfoProv>() == IPE_PROV_BYTES);
    assert!(size_of::<InfoProvEnt>() == IPE_PROV_ENT_BYTES);
};

static NODES: AtomicPtr<OwnedNode> = AtomicPtr::new(null_mut());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static READY: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn snprintf(buffer: *mut c_char, bytes: usize, format: *const c_char, ...) -> c_int;
    #[cfg(ghc_rts_debug)]
    fn debugBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
}

unsafe fn alloc(bytes: usize, label: &'static core::ffi::CStr) -> *mut u8 {
    let result = unsafe { stgMallocBytes(bytes, label.as_ptr()) }.cast::<u8>();
    if result.is_null() {
        unsafe { barf(c"IPE allocation failed".as_ptr()) };
    }
    result
}

unsafe fn copy_block(source: *const u8, size: usize, label: &'static core::ffi::CStr) -> *mut u8 {
    unsafe {
        let total = 8usize
            .checked_add(size)
            .unwrap_or_else(|| barf(c"IPE block is too large".as_ptr()));
        let target = alloc(total, label);
        ptr::copy_nonoverlapping(source, target, total);
        target
    }
}

// Note [Owned native IPE registration]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Constructors can register IPE data before initIpe. Copy the generated
// buffers before publishing a node. This keeps lookup data live if the
// module that registered it is later unloaded. Keep the copies across
// exitIpe because a process can initialize the RTS more than once.
/// Copy a generated IPE list and publish it without an RTS mutex.
///
/// # Safety
///
/// `node` and its buffer fields must describe live generated data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn registerInfoProvList(node: *mut IpeBufferListNode) {
    unsafe {
        if node.is_null() || (*node).tables.is_null() {
            barf(c"invalid IPE registration".as_ptr());
        }
        let count = (*node).count;
        let table_bytes = count
            .checked_mul(size_of::<*const c_void>())
            .unwrap_or_else(|| barf(c"IPE table is too large".as_ptr()));
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) as u32;
        (*node).node_id = id;
        let owned = alloc(size_of::<OwnedNode>(), c"IPE node").cast::<OwnedNode>();
        let tables = if count == 0 {
            null_mut()
        } else {
            alloc(table_bytes, c"IPE tables").cast::<*const c_void>()
        };
        if count != 0 {
            ptr::copy_nonoverlapping((*node).tables, tables, count);
        }
        let compressed = (*node).compressed != 0;
        let mut valid = !(*node).entries_block.is_null() && !(*node).string_table_block.is_null();
        if valid {
            valid = (*node).entries_block.cast::<u64>().read_unaligned() == MAGIC
                && (*node).string_table_block.cast::<u64>().read_unaligned() == MAGIC;
        }
        let entries = if valid && !compressed {
            copy_block((*node).entries_block, (*node).entries_size, c"IPE entries")
        } else {
            null_mut()
        };
        let strings = if valid && !compressed {
            copy_block(
                (*node).string_table_block,
                (*node).string_table_size,
                c"IPE strings",
            )
        } else {
            null_mut()
        };
        owned.write(OwnedNode {
            next: null_mut(),
            node_id: id,
            compressed,
            count,
            tables,
            entries,
            entries_size: (*node).entries_size,
            strings,
            strings_size: (*node).string_table_size,
            unit_id: (*node).unit_id,
            module_name: (*node).module_name,
            valid,
        });
        let mut old = NODES.load(Ordering::Relaxed);
        loop {
            (*owned).next = old;
            match NODES.compare_exchange_weak(old, owned, Ordering::Release, Ordering::Relaxed) {
                Ok(_) => return,
                Err(current) => old = current,
            }
        }
    }
}

/// Enable lookups after constructor registration.
#[unsafe(no_mangle)]
pub extern "C" fn initIpe() {
    READY.store(true, Ordering::Release);
}

/// Disable lookups until the next RTS initialization.
#[unsafe(no_mangle)]
pub extern "C" fn exitIpe() {
    READY.store(false, Ordering::Release);
}

unsafe fn find(info: *const c_void) -> Option<(*mut OwnedNode, usize)> {
    unsafe {
        if !READY.load(Ordering::Acquire) {
            return None;
        }
        let mut node = NODES.load(Ordering::Acquire);
        while !node.is_null() {
            if (*node).compressed {
                if IPE_ZSTD_AVAILABLE == 0 {
                    barf(c"compressed IPE data requires zstd, unavailable in this RTS".as_ptr());
                }
                barf(c"compressed IPE data is not supported by the Rust RTS".as_ptr());
            }
            for index in 0..(*node).count {
                if (*node).tables.add(index).read() == info {
                    return Some((node, index));
                }
            }
            node = (*node).next;
        }
        None
    }
}

unsafe fn string(node: *mut OwnedNode, index: u32) -> *const c_char {
    unsafe {
        if index as usize >= (*node).strings_size {
            barf(c"IPE string index is out of range".as_ptr());
        }
        (*node)
            .strings
            .add(IPE_STRINGS_DATA + index as usize)
            .cast()
    }
}

/// Return a stable identifier even when provenance data was stripped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lookupIPEId(info: *const c_void) -> u64 {
    unsafe {
        match find(info) {
            Some((node, index)) => ((*node).node_id as u64) << 32 | index as u64,
            None => 0,
        }
    }
}

/// Materialize provenance for an info table pointer.
///
/// # Safety
///
/// `out` must point to writable `InfoProvEnt` storage on success.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lookupIPE(info: *const c_void, out: *mut InfoProvEnt) -> bool {
    unsafe {
        let Some((node, index)) = find(info) else {
            return false;
        };
        if !(*node).valid {
            return false;
        }
        if out.is_null() || (index + 1) * IPE_ENTRY_BYTES > (*node).entries_size {
            barf(c"invalid IPE lookup output or entry".as_ptr());
        }
        let entry = (*node)
            .entries
            .add(IPE_ENTRIES_DATA + index * IPE_ENTRY_BYTES)
            .cast::<IpeBufferEntry>()
            .read_unaligned();
        out.write(InfoProvEnt {
            info,
            prov: InfoProv {
                info_prov_id: ((*node).node_id as u64) << 32 | index as u64,
                table_name: string(node, entry.table_name),
                closure_desc: entry.closure_desc,
                ty_desc: string(node, entry.ty_desc),
                label: string(node, entry.label),
                unit_id: string(node, (*node).unit_id),
                module: string(node, (*node).module_name),
                src_file: string(node, entry.src_file),
                src_span: string(node, entry.src_span),
            },
        });
        true
    }
}

/// Format the closure descriptor as a decimal number.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn formatClosureDescIpe(ipe: *const InfoProvEnt, output: *mut c_char) {
    unsafe {
        snprintf(
            output,
            IPE_DESC_BUFFER_BYTES,
            c"%u".as_ptr(),
            (*ipe).prov.closure_desc,
        );
    }
}

/// Print one provenance record in the debug RTS.
#[cfg(ghc_rts_debug)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn printIPE(info: *const c_void) {
    unsafe {
        let mut entry = core::mem::MaybeUninit::<InfoProvEnt>::uninit();
        if lookupIPE(info, entry.as_mut_ptr()) {
            let entry = entry.assume_init();
            debugBelch(
                c"%p: %s %s:%s\n".as_ptr(),
                info,
                entry.prov.table_name,
                entry.prov.unit_id,
                entry.prov.module,
            );
        } else {
            debugBelch(c"%p: no IPE entry\n".as_ptr(), info);
        }
    }
}
