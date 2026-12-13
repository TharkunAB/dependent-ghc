#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::hint::spin_loop;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU8, AtomicU16, AtomicUsize, Ordering};

include!(env!("NONMOVING_TRACE_ONE_LAYOUT_RS"));

unsafe extern "C" {
    static mblock_address_space: u8;
    static mut oldest_gen: *mut u8;
    static mut nonmovingHeap: u8;
    static mut nonmovingMarkEpoch: u8;
    static static_flag: u32;
    static stg_WHITEHOLE_info: u8;
    static mut nonmoving_compact_objects: *mut u8;
    static mut nonmoving_marked_compact_objects: *mut u8;
    static mut n_nonmoving_compact_blocks: usize;
    static mut n_nonmoving_marked_compact_blocks: usize;
    fn barf(format: *const c_char, ...) -> !;
    fn markQueuePush(queue: *mut u8, entry: *const u8);
    fn markQueuePushClosure(queue: *mut u8, closure: *mut u8, origin: *mut *mut u8);
    fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8);
    fn ghc_rust_nonmoving_finish_mark(closure: *mut u8);
    fn ghc_rust_nonmoving_mark_fun_args(queue: *mut u8, fun: *mut u8, args: *mut u8, count: usize);
    fn ghc_rust_nonmoving_trace_tso(queue: *mut u8, tso: *mut u8);
    fn ghc_rust_nonmoving_trace_stack(queue: *mut u8, stack: *mut u8);
    fn ghc_rust_nonmoving_trace_stack_range(queue: *mut u8, start: *mut usize, end: *mut usize);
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
fn untag(pointer: *mut u8) -> *mut u8 {
    ptr::with_exposed_provenance_mut(pointer.addr() & !TAG_MASK_VALUE)
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn heap_allocated(pointer: *mut u8) -> bool {
    unsafe {
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_BEGIN);
        let end = read::<usize>(range, HEAP_END);
        pointer.addr() >= begin && pointer.addr() < end
    }
}

#[inline]
unsafe fn push_field(queue: *mut u8, object: *mut u8, offset: usize) {
    unsafe {
        let slot = object.add(offset).cast::<*mut u8>();
        markQueuePushClosure(queue, slot.read(), slot);
    }
}

#[inline]
unsafe fn push_mut_field(queue: *mut u8, object: *mut u8, offset: usize) {
    unsafe {
        let slot = object.add(offset).cast::<*mut u8>();
        let value = AtomicPtr::from_ptr(slot).load(Ordering::Acquire);
        markQueuePushClosure(queue, value, slot);
    }
}

unsafe fn push_payload(queue: *mut u8, closure: *mut u8, offset: usize, count: usize) {
    unsafe {
        for index in 0..count {
            push_field(queue, closure, offset + index * size_of::<usize>());
        }
    }
}

unsafe fn push_srt(queue: *mut u8, info: *mut u8, thunk: bool) {
    unsafe {
        let (bytes, field) = if thunk {
            (THUNK_INFO_BYTES, THUNK_SRT)
        } else {
            (FUN_INFO_BYTES, FUN_SRT)
        };
        let table = info.sub(bytes);
        let displacement = read::<i32>(table, field) as isize;
        if displacement != 0 {
            markQueuePushClosure_(queue, info.wrapping_offset(displacement));
        }
    }
}

unsafe fn bump_static_link(slot: *mut usize) -> bool {
    unsafe {
        let word = AtomicUsize::from_ptr(slot);
        let current_flag = static_flag as usize;
        let mut old = word.load(Ordering::Acquire);
        loop {
            if old & STATIC_BITS_VALUE == current_flag {
                return false;
            }
            let new = (old & !STATIC_BITS_VALUE) | current_flag;
            match word.compare_exchange_weak(old, new, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return true,
                Err(actual) => old = actual,
            }
        }
    }
}

unsafe fn trace_static(queue: *mut u8, closure: *mut u8, info: *mut u8, kind: usize) {
    unsafe {
        if matches!(kind, TYPE_CONSTR_0_1 | TYPE_CONSTR_0_2 | TYPE_CONSTR_NOCAF) {
            return;
        }
        let table = info.sub(INFO_BYTES);
        let pointers = read::<u16>(table, INFO_PTRS) as usize;
        let nonpointers = read::<u16>(table, INFO_NPTRS) as usize;
        let link_index = if kind == TYPE_THUNK_STATIC || kind == TYPE_IND_STATIC {
            1
        } else {
            pointers + nonpointers
        };
        let link = closure
            .add(CLOSURE_PAYLOAD + link_index * size_of::<usize>())
            .cast::<usize>();
        match kind {
            TYPE_THUNK_STATIC => {
                if read::<i32>(info.sub(THUNK_INFO_BYTES), THUNK_SRT) != 0 && bump_static_link(link)
                {
                    push_srt(queue, info, true);
                }
            }
            TYPE_FUN_STATIC => {
                if (read::<i32>(info.sub(FUN_INFO_BYTES), FUN_SRT) != 0 || pointers != 0)
                    && bump_static_link(link)
                {
                    push_srt(queue, info, false);
                    push_payload(queue, closure, CLOSURE_PAYLOAD, pointers);
                }
            }
            TYPE_IND_STATIC => {
                if bump_static_link(link) {
                    push_field(queue, closure, IND_INDIRECTEE);
                }
            }
            TYPE_CONSTR | TYPE_CONSTR_1_0 | TYPE_CONSTR_2_0 | TYPE_CONSTR_1_1 => {
                if bump_static_link(link) {
                    push_payload(queue, closure, CLOSURE_PAYLOAD, pointers);
                }
            }
            TYPE_WHITEHOLE => {}
            _ => barf(
                c"native nonmoving mark: unexpected static type %d".as_ptr(),
                kind as i32,
            ),
        }
    }
}

unsafe fn segment_is_markable(pointer: *mut u8) -> bool {
    unsafe {
        let segment_addr = pointer.addr() & !SEGMENT_MASK_VALUE;
        let segment = ptr::with_exposed_provenance_mut::<u8>(segment_addr);
        let descriptor = descriptor_for(segment);
        let allocator_index = read::<u16>(descriptor, BDESC_ALLOCATOR_IDX) as usize;
        let allocators = read::<*mut u8>(ptr::addr_of!(nonmovingHeap), HEAP_ALLOCATORS);
        if allocators.is_null() {
            barf(c"native nonmoving mark: no segment allocators".as_ptr());
        }
        let allocator = allocators.add(allocator_index * ALLOCATOR_BYTES);
        let block_size = read::<u16>(allocator, ALLOCATOR_BLOCK_SIZE) as usize;
        let block_count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT) as usize;
        if block_size == 0 || block_count == 0 {
            barf(c"native nonmoving mark: invalid segment allocator".as_ptr());
        }
        let start = (segment_addr + SEGMENT_HEADER_BYTES + block_count + size_of::<usize>() - 1)
            & !(size_of::<usize>() - 1);
        let Some(offset) = pointer.addr().checked_sub(start) else {
            barf(c"native nonmoving mark: closure before segment blocks".as_ptr());
        };
        let index = offset / block_size;
        if index >= block_count {
            barf(c"native nonmoving mark: closure beyond segment blocks".as_ptr());
        }
        let mark = AtomicU8::from_ptr(segment.add(SEGMENT_BITMAP + index));
        let old = mark.load(Ordering::Acquire);
        let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire);
        if old == epoch {
            return false;
        }
        let snapshot = read::<u16>(descriptor, BDESC_NEXT_FREE_SNAP) as usize;
        pointer.addr() < start + snapshot * block_size || old != 0
    }
}

unsafe fn mark_compact(pointer: *mut u8, descriptor: *mut u8, flags: usize) {
    unsafe {
        if flags & BF_NONMOVING_SWEEPING_VALUE == 0 {
            return;
        }
        let block = read::<*mut u8>(descriptor, BDESC_START);
        let owner = read::<*mut u8>(block, COMPACT_OWNER);
        if owner.is_null() {
            barf(c"native nonmoving mark: compact owner is null".as_ptr());
        }
        let owner_descriptor = descriptor_for(owner);
        let mark = AtomicU16::from_ptr(owner_descriptor.add(BDESC_FLAGS).cast());
        let old = mark.load(Ordering::Acquire) as usize;
        if old & BF_MARKED_VALUE != 0 {
            return;
        }
        let previous = read::<*mut u8>(owner_descriptor, BDESC_BACK);
        let next = read::<*mut u8>(owner_descriptor, BDESC_LINK);
        if previous.is_null() {
            if nonmoving_compact_objects != owner_descriptor {
                barf(c"native nonmoving mark: compact is not on old list".as_ptr());
            }
            nonmoving_compact_objects = next;
        } else {
            write(previous, BDESC_LINK, next);
        }
        if !next.is_null() {
            write(next, BDESC_BACK, previous);
        }
        let marked = nonmoving_marked_compact_objects;
        write(owner_descriptor, BDESC_LINK, marked);
        write(owner_descriptor, BDESC_BACK, ptr::null_mut::<u8>());
        if !marked.is_null() {
            write(marked, BDESC_BACK, owner_descriptor);
        }
        nonmoving_marked_compact_objects = owner_descriptor;
        let blocks = read::<usize>(owner, COMPACT_TOTAL_WORDS) / BLOCK_SIZE_WORDS;
        n_nonmoving_compact_blocks = n_nonmoving_compact_blocks
            .checked_sub(blocks)
            .unwrap_or_else(|| barf(c"native nonmoving mark: compact block underflow".as_ptr()));
        n_nonmoving_marked_compact_blocks = n_nonmoving_marked_compact_blocks
            .checked_add(blocks)
            .unwrap_or_else(|| barf(c"native nonmoving mark: compact block overflow".as_ptr()));
        mark.store((old | BF_MARKED_VALUE) as u16, Ordering::Release);
        let _ = pointer;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueuePushArray(queue: *mut u8, array: *mut u8, start: usize) {
    unsafe {
        let array = untag(array);
        if heap_allocated(array) && read::<*mut u8>(descriptor_for(array), BDESC_GEN) != oldest_gen
        {
            return;
        }
        let entry = [(array.addr() & !TAG_MASK_VALUE) | MARK_ARRAY_VALUE, start];
        markQueuePush(queue, entry.as_ptr().cast());
    }
}

unsafe fn trace_dynamic(
    queue: *mut u8,
    closure: *mut u8,
    info: *mut u8,
    kind: usize,
    origin: *mut *mut u8,
) -> (*mut u8, bool) {
    unsafe {
        let table = info.sub(INFO_BYTES);
        let pointers = read::<u16>(table, INFO_PTRS) as usize;
        match kind {
            TYPE_MVAR_CLEAN | TYPE_MVAR_DIRTY => {
                for offset in [MVAR_HEAD, MVAR_TAIL, MVAR_VALUE] {
                    push_mut_field(queue, closure, offset);
                }
            }
            TYPE_TVAR => {
                for offset in [TVAR_CURRENT, TVAR_WATCH_QUEUE] {
                    push_mut_field(queue, closure, offset);
                }
            }
            TYPE_FUN | TYPE_FUN_0_1 | TYPE_FUN_0_2 | TYPE_FUN_1_0 | TYPE_FUN_2_0 | TYPE_FUN_1_1 => {
                push_srt(queue, info, false);
                push_payload(queue, closure, CLOSURE_PAYLOAD, pointers);
            }
            TYPE_THUNK | TYPE_THUNK_0_1 | TYPE_THUNK_0_2 | TYPE_THUNK_1_0 | TYPE_THUNK_2_0
            | TYPE_THUNK_1_1 => {
                push_srt(queue, info, true);
                push_payload(queue, closure, THUNK_PAYLOAD, pointers);
            }
            TYPE_CONSTR | TYPE_CONSTR_NOCAF | TYPE_CONSTR_0_1 | TYPE_CONSTR_0_2
            | TYPE_CONSTR_1_0 | TYPE_CONSTR_2_0 | TYPE_CONSTR_1_1 | TYPE_WEAK | TYPE_PRIM
            | TYPE_MUT_PRIM => push_payload(queue, closure, CLOSURE_PAYLOAD, pointers),
            TYPE_BCO => {
                for offset in [BCO_INSTRS, BCO_LITERALS, BCO_PTRS] {
                    push_field(queue, closure, offset);
                }
            }
            TYPE_IND | TYPE_BLACKHOLE => {
                let slot = closure.add(IND_INDIRECTEE).cast::<*mut u8>();
                let indirectee = AtomicPtr::from_ptr(slot).load(Ordering::Acquire);
                markQueuePushClosure(queue, indirectee, slot);
                if !origin.is_null()
                    && (kind == TYPE_IND || indirectee.addr() & TAG_MASK_VALUE != 0)
                {
                    return (indirectee, true);
                }
            }
            TYPE_MUT_VAR_CLEAN | TYPE_MUT_VAR_DIRTY => {
                push_mut_field(queue, closure, MUT_VAR_VALUE);
            }
            TYPE_BLOCKING_QUEUE => {
                for offset in [BQ_BH, BQ_OWNER, BQ_QUEUE, BQ_LINK] {
                    push_field(queue, closure, offset);
                }
            }
            TYPE_THUNK_SELECTOR => {
                push_field(queue, closure, SELECTOR_SELECTEE);
            }
            TYPE_AP_STACK => {
                push_field(queue, closure, AP_STACK_FUN);
                let start = closure.add(AP_STACK_PAYLOAD).cast::<usize>();
                let count = read::<usize>(closure, AP_STACK_SIZE);
                ghc_rust_nonmoving_trace_stack_range(queue, start, start.add(count));
            }
            TYPE_PAP | TYPE_AP => {
                let (fun_offset, args_offset, count_offset) = if kind == TYPE_PAP {
                    (PAP_FUN, PAP_PAYLOAD, PAP_N_ARGS)
                } else {
                    (AP_FUN, AP_PAYLOAD, AP_N_ARGS)
                };
                let fun = read::<*mut u8>(closure, fun_offset);
                push_field(queue, closure, fun_offset);
                let count = read::<u16>(closure, count_offset) as usize;
                ghc_rust_nonmoving_mark_fun_args(queue, fun, closure.add(args_offset), count);
            }
            TYPE_ARR_WORDS | TYPE_TREC_CHUNK | TYPE_COMPACT_NFDATA => {}
            TYPE_MUT_ARR_PTRS_CLEAN
            | TYPE_MUT_ARR_PTRS_DIRTY
            | TYPE_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_MUT_ARR_PTRS_FROZEN_DIRTY => {
                markQueuePushArray(queue, closure, 0);
            }
            TYPE_SMALL_MUT_ARR_PTRS_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_DIRTY
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY => {
                let count = read::<usize>(closure, SMALL_ARR_PTRS);
                for index in 0..count {
                    let slot = closure
                        .add(SMALL_ARR_PAYLOAD + index * size_of::<usize>())
                        .cast::<*mut u8>();
                    let child = AtomicPtr::from_ptr(slot).load(Ordering::Acquire);
                    if child.is_null() || child.addr() == usize::MAX {
                        break;
                    }
                    let maybe_slop = child.addr() < count - index;
                    if maybe_slop && index != 0 {
                        let previous = slot.sub(1);
                        if AtomicPtr::from_ptr(previous).load(Ordering::Relaxed).addr()
                            == usize::MAX
                        {
                            break;
                        }
                    }
                    markQueuePushClosure(
                        queue,
                        child,
                        if maybe_slop { ptr::null_mut() } else { slot },
                    );
                }
            }
            TYPE_TSO => ghc_rust_nonmoving_trace_tso(queue, closure),
            TYPE_STACK => {
                let slot = AtomicU8::from_ptr(closure.add(STACK_MARKING));
                let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire);
                let old = slot.load(Ordering::Acquire);
                if old == epoch {
                    return (ptr::null_mut(), false);
                }
                if let Err(actual) =
                    slot.compare_exchange(old, epoch, Ordering::AcqRel, Ordering::Acquire)
                {
                    if actual == epoch {
                        return (ptr::null_mut(), false);
                    }
                    slot.store(epoch, Ordering::Release);
                }
                ghc_rust_nonmoving_trace_stack(queue, closure);
            }
            TYPE_CONTINUATION => {
                let count = read::<usize>(closure, CONT_STACK_SIZE);
                let start = closure.add(CONT_STACK).cast::<usize>();
                ghc_rust_nonmoving_trace_stack_range(queue, start, start.add(count));
            }
            TYPE_WHITEHOLE => return (ptr::null_mut(), false),
            _ => barf(
                c"native nonmoving mark: unsupported closure type %d".as_ptr(),
                kind as i32,
            ),
        }
        (ptr::null_mut(), true)
    }
}

// Note [Sequential nonmoving mark order]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Check the segment snapshot before reading a closure. Push all child pointers
// before publishing the mark bit. Only then can sweeping count the object live.

/// Trace one nonmoving closure and publish its mark after its children.
///
/// # Safety
///
/// The caller owns the mark queue. The collector stops all mutators.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_trace_one(
    queue: *mut u8,
    closure: *mut u8,
    origin: *mut *mut u8,
) {
    unsafe {
        if closure.is_null() {
            return;
        }
        let original = closure;
        let tag = original.addr() & TAG_MASK_VALUE;
        let mut current = closure;
        loop {
            let object = untag(current);
            if !heap_allocated(object) {
                let info = AtomicPtr::from_ptr(object.cast()).load(Ordering::Acquire);
                if info == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                    spin_loop();
                    continue;
                }
                let kind = read::<u16>(info.sub(INFO_BYTES), INFO_TYPE) as usize;
                trace_static(queue, object, info, kind);
                break;
            }
            let descriptor = descriptor_for(object);
            if read::<*mut u8>(descriptor, BDESC_GEN) != oldest_gen {
                break;
            }
            let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast())
                .load(Ordering::Acquire) as usize;
            if flags & BF_COMPACT_VALUE != 0 {
                mark_compact(object, descriptor, flags);
                break;
            }
            if flags & BF_NONMOVING_VALUE == 0 {
                if flags & BF_PINNED_VALUE != 0 {
                    return;
                }
                barf(c"native nonmoving mark: invalid heap closure".as_ptr());
            }
            if flags & BF_LARGE_VALUE != 0 {
                if flags & BF_NONMOVING_SWEEPING_VALUE == 0 || flags & BF_MARKED_VALUE != 0 {
                    break;
                }
            } else if !segment_is_markable(object) {
                break;
            }
            let info = AtomicPtr::from_ptr(object.cast()).load(Ordering::Acquire);
            if info == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                spin_loop();
                continue;
            }
            let kind = read::<u16>(info.sub(INFO_BYTES), INFO_TYPE) as usize;
            let (next, publish) = trace_dynamic(queue, object, info, kind, origin);
            if !publish {
                break;
            }
            ghc_rust_nonmoving_finish_mark(object);
            if next.is_null() {
                break;
            }
            current = next;
        }
        if !origin.is_null() && untag(original) != untag(current) {
            let target = untag(current);
            if !heap_allocated(target)
                || AtomicU16::from_ptr(descriptor_for(target).add(BDESC_FLAGS).cast())
                    .load(Ordering::Acquire) as usize
                    & BF_NONMOVING_VALUE
                    != 0
            {
                let tagged = ptr::with_exposed_provenance_mut(target.addr() | tag);
                let _ = AtomicPtr::from_ptr(origin).compare_exchange(
                    original,
                    tagged,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
            }
        }
    }
}
