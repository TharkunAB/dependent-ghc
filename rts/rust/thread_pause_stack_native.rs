#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("THREAD_PAUSE_STACK_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const UPDATE_BYTES: usize = UPDATE_WORDS * WORD_BYTES;
const UNDERFLOW_BYTES: usize = UNDERFLOW_WORDS * WORD_BYTES;
const _: () = assert!(WORD_BYTES == 8 && UPDATE_WORDS == 2 && UNDERFLOW_WORDS == 2);

#[repr(C)]
struct StackGap {
    words: usize,
    next: *mut StackGap,
}

unsafe extern "C" {
    static RtsFlags: u8;
    static mut ghc_hs_iface: *mut u8;
    static stg_marked_upd_frame_info: u8;
    static stg_bh_upd_frame_info: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_BLACKHOLE_info: u8;
    static __stg_EAGER_BLACKHOLE_info: u8;
    static stg_CAF_BLACKHOLE_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    static stg_STACK_info: u8;
    static stg_enter_info: u8;
    static stg_stack_underflow_frame_d_info: u8;
    static stg_stack_underflow_frame_v16_info: u8;
    static stg_stack_underflow_frame_v32_info: u8;
    static stg_stack_underflow_frame_v64_info: u8;
    static vectorSupportGlobalVar: c_int;
    static nonmoving_write_barrier_enabled: usize;
    fn maybePerformBlockedException(cap: *mut c_void, tso: *mut u8) -> c_int;
    fn raiseAsync(
        cap: *mut c_void,
        tso: *mut u8,
        exception: *mut u8,
        stop_at_atomically: bool,
        stop_here: *mut u8,
    ) -> *mut u8;
    fn updateThunk(cap: *mut c_void, tso: *mut u8, thunk: *mut u8, value: *mut u8);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut u8);
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn dirty_STACK(cap: *mut c_void, stack: *mut u8);
    fn throwToSelf(cap: *mut c_void, tso: *mut u8, exception: *mut u8);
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
unsafe fn load_info(closure: *mut u8, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast()).load(order) }
}

#[inline]
unsafe fn store_info(closure: *mut u8, info: *mut u8, order: Ordering) {
    unsafe { AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast()).store(info, order) }
}

#[inline]
unsafe fn frame_type(info: *mut u8) -> usize {
    unsafe { info.sub(RET_TYPE_BACK).cast::<u32>().read() as usize }
}

#[inline]
unsafe fn closure_type(info: *mut u8) -> usize {
    unsafe { info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize }
}

#[inline]
unsafe fn frame_words(frame: *mut u8, info: *mut u8, kind: usize) -> usize {
    unsafe {
        match kind {
            TYPE_UPDATE => UPDATE_WORDS,
            TYPE_UNDERFLOW => UNDERFLOW_WORDS,
            TYPE_STOP => 1,
            TYPE_RET_FUN => RET_FUN_WORDS + read::<usize>(frame, RET_FUN_SIZE),
            TYPE_RET_BIG => {
                let offset = info.sub(RET_LAYOUT_BACK).cast::<i32>().read() as isize;
                1 + info.wrapping_offset(offset).cast::<usize>().read()
            }
            TYPE_RET_BCO => {
                let bco = read::<*mut u8>(frame, WORD_BYTES);
                2 + read::<usize>(bco, BCO_BITMAP)
            }
            _ => 1 + (read::<usize>(info.sub(RET_LAYOUT_BACK), 0) & BITMAP_SIZE_MASK_VALUE),
        }
    }
}

#[inline]
fn is_blackhole_info(info: *mut u8) -> bool {
    info == (&raw const stg_BLACKHOLE_info).cast_mut()
        || info == (&raw const __stg_EAGER_BLACKHOLE_info).cast_mut()
        || info == (&raw const stg_CAF_BLACKHOLE_info).cast_mut()
}

#[inline]
unsafe fn blackhole_owner(tso: *mut u8, blackhole: *mut u8) -> bool {
    unsafe {
        let ind = read::<*mut u8>(blackhole, INDIRECTEE).map_addr(|addr| addr & !7);
        if ind == tso {
            return true;
        }
        if ind.is_null() {
            barf(c"threadPaused: blackhole without an owner".as_ptr());
        }
        let info = load_info(ind, Ordering::Relaxed);
        (info == (&raw const stg_BLOCKING_QUEUE_CLEAN_info).cast_mut()
            || info == (&raw const stg_BLOCKING_QUEUE_DIRTY_info).cast_mut())
            && read::<*mut u8>(ind, BQ_OWNER) == tso
    }
}

unsafe fn update_adjacent_frames(
    cap: *mut u8,
    tso: *mut u8,
    highest: *mut u8,
    count: usize,
    next: *mut StackGap,
) -> *mut StackGap {
    unsafe {
        let master = read::<*mut u8>(highest, UPDATE_UPDATEE);
        let mut lower = highest.sub(UPDATE_BYTES);
        let gap = lower.cast::<StackGap>();
        for _ in 1..count {
            let updatee = read::<*mut u8>(lower, UPDATE_UPDATEE);
            let info = load_info(updatee, Ordering::Relaxed);
            let kind = closure_type(info);
            if updatee != master && kind != TYPE_IND && kind != TYPE_IND_STATIC {
                updateThunk(cap.cast(), tso, updatee, master);
            }
            lower = lower.sub(UPDATE_BYTES);
        }
        gap.write(StackGap {
            words: (count - 1) * UPDATE_WORDS,
            next,
        });
        gap
    }
}

// Note [Native update-frame squeezing]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep the highest updatee in each adjacent group. Point the lower updatees
// to it before moving stack words. Gaps live in frames that will be removed.
// The copy walks from the highest gap down so live frames do not overlap.
unsafe fn stack_squeeze(cap: *mut u8, tso: *mut u8, bottom: *mut u8) {
    unsafe {
        let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let original_sp = read::<*mut u8>(stack, STACK_SP);
        let mut frame = original_sp;
        let mut adjacent = 0usize;
        let mut gap = original_sp.sub(UPDATE_BYTES).cast::<StackGap>();
        while frame.addr() <= bottom.addr() {
            let info = load_info(frame, Ordering::Relaxed);
            let kind = frame_type(info);
            if kind == TYPE_UPDATE {
                adjacent += 1;
                frame = frame.add(UPDATE_BYTES);
                continue;
            }
            if adjacent > 1 {
                gap = update_adjacent_frames(cap, tso, frame.sub(UPDATE_BYTES), adjacent, gap);
            }
            adjacent = 0;
            frame = frame.add(frame_words(frame, info, kind) * WORD_BYTES);
        }
        if adjacent > 1 {
            gap = update_adjacent_frames(cap, tso, frame.sub(UPDATE_BYTES), adjacent, gap);
        }

        let mut next_gap_start = gap.cast::<u8>().add(UPDATE_BYTES);
        let mut sp = next_gap_start;
        while gap.addr() > original_sp.addr() {
            let gap_start = next_gap_start;
            let gap_end = gap_start.sub((*gap).words * WORD_BYTES);
            gap = (*gap).next;
            next_gap_start = gap.cast::<u8>().add(UPDATE_BYTES);
            let bytes = gap_end.addr() - next_gap_start.addr();
            sp = sp.sub(bytes);
            ptr::copy(next_gap_start, sp, bytes);
        }
        write(stack, STACK_SP, sp);
    }
}

/// Prepare a stopped TSO for GC and mark its pending update frames.
///
/// # Safety
///
/// `cap` must own `tso` and its stack. All frames must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn threadPaused(cap: *mut u8, tso: *mut u8) {
    unsafe {
        maybePerformBlockedException(cap.cast(), tso);
        if read::<u16>(tso, TSO_WHAT_NEXT) as usize == THREAD_KILLED_VALUE {
            return;
        }
        if AtomicUsize::from_ptr((&raw const nonmoving_write_barrier_enabled).cast_mut())
            .load(Ordering::Relaxed)
            != 0
        {
            barf(c"threadPaused: nonmoving GC is not supported".as_ptr());
        }
        let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let end = stack.add(STACK_DATA + read::<u32>(stack, STACK_SIZE) as usize * WORD_BYTES);
        let mut frame = read::<*mut u8>(stack, STACK_SP);
        let mut words_to_squeeze = 0usize;
        let mut weight = 0usize;
        let mut weight_pending = 0usize;
        let mut prev_update = false;

        while frame.addr() < end.addr() {
            let info = load_info(frame, Ordering::Relaxed);
            let kind = frame_type(info);
            if kind == TYPE_UPDATE {
                let frame_info = load_info(frame, Ordering::Acquire);
                if frame_info == (&raw const stg_marked_upd_frame_info).cast_mut() {
                    if prev_update {
                        words_to_squeeze += UPDATE_WORDS;
                        weight += weight_pending;
                    }
                    break;
                }
                store_info(
                    frame,
                    (&raw const stg_marked_upd_frame_info).cast_mut(),
                    Ordering::Relaxed,
                );
                let blackhole = read::<*mut u8>(frame, UPDATE_UPDATEE);
                loop {
                    let bh_info = load_info(blackhole, Ordering::Acquire);
                    if (is_blackhole_info(bh_info) && !blackhole_owner(tso, blackhole))
                        || bh_info == (&raw const stg_WHITEHOLE_info).cast_mut()
                    {
                        raiseAsync(cap.cast(), tso, ptr::null_mut(), false, frame);
                        let new_sp = frame.add(UPDATE_BYTES - 2 * WORD_BYTES);
                        write(new_sp, WORD_BYTES, blackhole);
                        write(new_sp, 0, (&raw const stg_enter_info).cast_mut());
                        write(stack, STACK_SP, new_sp);
                        frame = new_sp.add(2 * WORD_BYTES);
                        prev_update = false;
                        break;
                    }
                    if frame_info != (&raw const stg_bh_upd_frame_info).cast_mut()
                        && !is_blackhole_info(bh_info)
                    {
                        let slot = AtomicPtr::from_ptr(blackhole.add(CLOSURE_INFO).cast());
                        if slot
                            .compare_exchange(
                                bh_info,
                                (&raw const stg_WHITEHOLE_info).cast_mut(),
                                Ordering::AcqRel,
                                Ordering::Acquire,
                            )
                            .is_err()
                        {
                            core::hint::spin_loop();
                            continue;
                        }
                        write(blackhole, INDIRECTEE, tso);
                        store_info(
                            blackhole,
                            (&raw const stg_BLACKHOLE_info).cast_mut(),
                            Ordering::Release,
                        );
                    }
                    recordClosureMutated(cap.cast(), blackhole);
                    frame = frame.add(UPDATE_BYTES);
                    if prev_update {
                        words_to_squeeze += UPDATE_WORDS;
                        weight += weight_pending;
                        weight_pending = 0;
                    }
                    prev_update = true;
                    break;
                }
                continue;
            }
            if kind == TYPE_UNDERFLOW || kind == TYPE_STOP {
                break;
            }
            let size = frame_words(frame, info, kind);
            if size == 0 || frame.addr() + size * WORD_BYTES > end.addr() {
                barf(c"threadPaused: invalid stack frame".as_ptr());
            }
            weight_pending += size;
            frame = frame.add(size * WORD_BYTES);
            prev_update = false;
        }

        let should_squeeze = (weight <= 8 && words_to_squeeze > 0) || weight < words_to_squeeze;
        let flags = AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast());
        if read::<bool>(&raw const RtsFlags, FLAGS_SQUEEZE) && should_squeeze {
            stack_squeeze(cap, tso, frame);
            flags.fetch_or(TSO_SQUEEZED_VALUE as u32, Ordering::Relaxed);
        } else {
            flags.fetch_and(!(TSO_SQUEEZED_VALUE as u32), Ordering::Relaxed);
        }
    }
}

#[inline]
fn underflow_info() -> *mut u8 {
    unsafe {
        match vectorSupportGlobalVar {
            3 => (&raw const stg_stack_underflow_frame_v64_info).cast_mut(),
            2 => (&raw const stg_stack_underflow_frame_v32_info).cast_mut(),
            1 => (&raw const stg_stack_underflow_frame_v16_info).cast_mut(),
            _ => (&raw const stg_stack_underflow_frame_d_info).cast_mut(),
        }
    }
}

/// Grow the current TSO stack or raise its stack limit exception.
///
/// # Safety
///
/// `cap` must own `tso`. The TSO stack must contain complete frames.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn threadStackOverflow(cap: *mut u8, tso: *mut u8) {
    unsafe {
        let flags = read::<u32>(tso, TSO_FLAGS) as usize;
        let squeezed = flags & TSO_SQUEEZED_VALUE != 0;
        let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let old_size = read::<u32>(stack, STACK_SIZE) as usize;
        let old_data = stack.add(STACK_DATA);
        let old_end = old_data.add(old_size * WORD_BYTES);
        let old_sp = read::<*mut u8>(stack, STACK_SP);
        let max = read::<u32>(&raw const RtsFlags, FLAGS_MAX_STACK) as usize;
        if max != 0 && read::<u32>(tso, TSO_TOTAL_STACK) as usize >= max {
            if squeezed {
                return;
            }
            let iface = ghc_hs_iface;
            let exception = read::<*mut u8>(iface, IFACE_STACK_OVERFLOW);
            throwToSelf(cap.cast(), tso, exception);
            return;
        }
        if squeezed && (old_sp.addr() - old_data.addr()) / WORD_BYTES >= BLOCK_WORDS {
            return;
        }

        let normal = read::<u32>(&raw const RtsFlags, FLAGS_CHUNK_SIZE) as usize;
        let chunk_words = if old_sp.addr() > old_data.addr() + old_size * WORD_BYTES / 2 {
            (2 * (old_size + STACK_WORDS)).max(normal)
        } else {
            normal
        };
        if chunk_words <= STACK_WORDS + UNDERFLOW_WORDS {
            barf(c"threadStackOverflow: stack chunk is too small".as_ptr());
        }

        write(cap, CAP_CURRENT_TSO, tso);
        let new_stack = allocate(cap.cast(), chunk_words);
        write(cap, CAP_CURRENT_TSO, ptr::null_mut::<u8>());
        write(
            new_stack,
            STACK_INFO,
            (&raw const stg_STACK_info).cast_mut(),
        );
        write(new_stack, STACK_DIRTY, 0u8);
        write(new_stack, STACK_MARKING, 0u8);
        let new_size = chunk_words - STACK_WORDS;
        write(new_stack, STACK_SIZE, new_size as u32);
        let new_end = new_stack.add(STACK_DATA + new_size * WORD_BYTES);
        write(new_stack, STACK_SP, new_end);
        let total = read::<u32>(tso, TSO_TOTAL_STACK);
        write(tso, TSO_TOTAL_STACK, total.wrapping_add(new_size as u32));

        let buffer = read::<u32>(&raw const RtsFlags, FLAGS_CHUNK_BUFFER) as usize;
        let copy_limit = old_sp
            .wrapping_add(buffer * WORD_BYTES)
            .addr()
            .min(old_end.addr());
        let room_end = old_sp.addr() + (new_size - UNDERFLOW_WORDS) * WORD_BYTES;
        let mut boundary = old_sp;
        while boundary.addr() < copy_limit {
            let info = load_info(boundary, Ordering::Relaxed);
            let size = frame_words(boundary, info, frame_type(info));
            if size == 0 || boundary.addr() + size * WORD_BYTES > old_end.addr() {
                barf(c"threadStackOverflow: invalid stack frame".as_ptr());
            }
            if boundary.addr() + size * WORD_BYTES > room_end {
                break;
            }
            boundary = boundary.add(size * WORD_BYTES);
        }

        let mut new_sp = new_end;
        if boundary != old_end {
            new_sp = new_sp.sub(UNDERFLOW_BYTES);
            write(new_sp, UNDERFLOW_INFO, underflow_info());
            write(new_sp, UNDERFLOW_NEXT, stack);
        }
        let copy_bytes = boundary.addr() - old_sp.addr();
        new_sp = new_sp.sub(copy_bytes);
        ptr::copy_nonoverlapping(old_sp, new_sp, copy_bytes);
        write(stack, STACK_SP, boundary);
        write(new_stack, STACK_SP, new_sp);
        write(tso, TSO_STACKOBJ, new_stack);
        dirty_STACK(cap.cast(), new_stack);
    }
}
