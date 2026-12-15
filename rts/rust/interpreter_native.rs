#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("INTERPRETER_NATIVE_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8);
const _: () = assert!(AP_WORDS * WORD_BYTES == AP_PAYLOAD);
const _: () = assert!(PAP_WORDS * WORD_BYTES == PAP_PAYLOAD);
const _: () = assert!(CONSTR_HEADER_WORDS * WORD_BYTES == CLOSURE_PAYLOAD);

unsafe extern "C" {
    static stg_apply_interp_info: u8;
    static stg_enter_info: u8;
    static stg_AP_info: u8;
    static stg_AP_NOUPD_info: u8;
    static stg_PAP_info: u8;
    static stg_ret_p_info: u8;
    static stg_ret_n_info: u8;
    static stg_ret_f_info: u8;
    static stg_ret_d_info: u8;
    static stg_ret_l_info: u8;
    static stg_ret_v_info: u8;
    static stg_ctoi_R1p_info: u8;
    static stg_ctoi_R1n_info: u8;
    static stg_ctoi_F1_info: u8;
    static stg_ctoi_D1_info: u8;
    static stg_ctoi_L1_info: u8;
    static stg_ctoi_V_info: u8;
    static stg_ap_n_info: u8;
    static stg_ap_v_info: u8;
    static stg_ap_f_info: u8;
    static stg_ap_d_info: u8;
    static stg_ap_l_info: u8;
    static stg_ap_p_info: u8;
    static stg_ap_pp_info: u8;
    static stg_ap_ppp_info: u8;
    static stg_ap_pppp_info: u8;
    static stg_ap_ppppp_info: u8;
    static stg_ap_pppppp_info: u8;
    static stg_stack_underflow_frame_d_info: u8;
    static stg_stack_underflow_frame_v16_info: u8;
    static stg_stack_underflow_frame_v32_info: u8;
    static stg_stack_underflow_frame_v64_info: u8;
    static mut g0: *mut u8;
    static large_alloc_lim: usize;
    fn getNewNursery(cap: *mut u8) -> bool;
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    fn threadPaused(cap: *mut c_void, tso: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read_unaligned() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write_unaligned(value) }
}

#[inline]
unsafe fn word(sp: *const u8, offset: usize) -> usize {
    unsafe { read(sp, offset * WORD_BYTES) }
}

#[inline]
unsafe fn put_word(sp: *mut u8, offset: usize, value: usize) {
    unsafe { write(sp, offset * WORD_BYTES, value) }
}

#[inline]
unsafe fn info_type(info: *const u8) -> usize {
    unsafe { info.sub(INFO_TYPE_BACK).cast::<u16>().read_unaligned() as usize }
}

#[inline]
unsafe fn constructor_tag(info: *const u8) -> usize {
    let tag = unsafe { info.sub(INFO_SRT_BACK).cast::<u32>().read_unaligned() } as usize;
    (tag + 1).min(TAG_MASK_VALUE)
}

// Note [Interpreter stack reads]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A bytecode offset can refer to an older stack chunk. Follow the underflow
// frame to find that chunk. Reads in the first chunk can use its final words.
#[inline]
unsafe fn stack_word(mut sp: *mut u8, mut stack: *mut u8, mut offset: usize) -> usize {
    unsafe {
        loop {
            let end = stack.add(STACK_DATA + read::<u32>(stack, STACK_SIZE) as usize * WORD_BYTES);
            let underflow = end.sub(UNDERFLOW_BYTES);
            let source = sp.wrapping_add(offset.wrapping_mul(WORD_BYTES));
            if source.addr() < underflow.addr() {
                return source.cast::<usize>().read_unaligned();
            }
            let info = read::<*const u8>(underflow, 0);
            if info == &raw const stg_stack_underflow_frame_d_info
                || info == &raw const stg_stack_underflow_frame_v16_info
                || info == &raw const stg_stack_underflow_frame_v32_info
                || info == &raw const stg_stack_underflow_frame_v64_info
            {
                let words = (underflow.addr() - sp.addr()) / WORD_BYTES;
                if offset < words {
                    barf(c"interpretBCO: invalid stack offset".as_ptr());
                }
                stack = read(underflow, UNDERFLOW_NEXT);
                sp = read(stack, STACK_SP);
                offset -= words;
            } else if source.addr() < end.addr() {
                return source.cast::<usize>().read_unaligned();
            } else {
                barf(c"interpretBCO: stack offset out of bounds".as_ptr());
            }
        }
    }
}

#[inline]
unsafe fn return_to_scheduler(
    cap: *mut u8,
    tso: *mut u8,
    stack: *mut u8,
    sp: *mut u8,
    what_next: u16,
    reason: usize,
    pause: bool,
) -> *mut u8 {
    unsafe {
        write(stack, STACK_SP, sp);
        write(tso, TSO_WHAT_NEXT, what_next);
        if pause {
            threadPaused(cap.cast(), tso.cast());
        }
        write(cap.add(CAP_REG_OFFSET), REG_RET, reason);
    }
    cap
}

#[inline]
unsafe fn need_gc(cap: *mut u8) -> bool {
    unsafe {
        let regs = cap.add(CAP_REG_OFFSET);
        let nursery = read::<*mut u8>(regs, REG_CURRENT_NURSERY);
        let no_next = read::<*mut u8>(nursery, BD_LINK).is_null();
        let fresh = no_next && !getNewNursery(cap);
        let generation = AtomicPtr::from_ptr(&raw mut g0).load(Ordering::Relaxed);
        let large = AtomicUsize::from_ptr(generation.add(GEN_NEW_LARGE_WORDS).cast())
            .load(Ordering::Relaxed);
        fresh || large >= large_alloc_lim
    }
}

#[inline]
fn pointer_apply_info(n: usize) -> *const u8 {
    match n {
        1 => &raw const stg_ap_p_info,
        2 => &raw const stg_ap_pp_info,
        3 => &raw const stg_ap_ppp_info,
        4 => &raw const stg_ap_pppp_info,
        5 => &raw const stg_ap_ppppp_info,
        6 => &raw const stg_ap_pppppp_info,
        _ => unsafe { barf(c"interpretBCO: invalid pointer apply arity".as_ptr()) },
    }
}

enum PointerReturn {
    Function(*mut u8, *mut u8),
    Continuation(*mut u8, *mut u8),
    Yield(*mut u8),
}

// Note [Returned native apply frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A return may enter an interpreted BCO or construct a PAP. Keep the apply
// frame in place when a compiled function must run in the scheduler. A new
// PAP returns to the next frame, which can be another apply frame.
unsafe fn return_pointer(
    cap: *mut u8,
    tso: *mut u8,
    stack: *mut u8,
    sp_lim: *mut u8,
    mut sp: *mut u8,
    mut tagged: usize,
) -> PointerReturn {
    unsafe {
        loop {
            let frame = word(sp, 0) as *const u8;
            if frame == &raw const stg_ctoi_R1p_info {
                let bco = word(sp, 1) as *mut u8;
                if info_type(read::<*const u8>(bco, 0)) != TYPE_BCO {
                    barf(c"interpretBCO: invalid pointer continuation".as_ptr());
                }
                sp = sp.sub(2 * WORD_BYTES);
                put_word(sp, 0, (&raw const stg_ret_p_info).addr());
                put_word(sp, 1, tagged);
                if need_gc(cap) {
                    return PointerReturn::Yield(return_to_scheduler(
                        cap,
                        tso,
                        stack,
                        sp,
                        THREAD_INTERPRET_VALUE as u16,
                        HEAP_OVERFLOW_VALUE,
                        true,
                    ));
                }
                return PointerReturn::Continuation(bco, sp);
            }
            let (n, m) = if frame == &raw const stg_ap_v_info {
                (1, 0)
            } else if frame == &raw const stg_ap_f_info
                || frame == &raw const stg_ap_d_info
                || frame == &raw const stg_ap_l_info
                || frame == &raw const stg_ap_n_info
                || frame == &raw const stg_ap_p_info
            {
                (1, 1)
            } else if frame == &raw const stg_ap_pp_info {
                (2, 2)
            } else if frame == &raw const stg_ap_ppp_info {
                (3, 3)
            } else if frame == &raw const stg_ap_pppp_info {
                (4, 4)
            } else if frame == &raw const stg_ap_ppppp_info {
                (5, 5)
            } else if frame == &raw const stg_ap_pppppp_info {
                (6, 6)
            } else {
                sp = sp.sub(2 * WORD_BYTES);
                put_word(sp, 0, (&raw const stg_ret_p_info).addr());
                put_word(sp, 1, tagged);
                return PointerReturn::Yield(return_to_scheduler(
                    cap,
                    tso,
                    stack,
                    sp,
                    THREAD_RUN_GHC_VALUE as u16,
                    THREAD_YIELDING_VALUE,
                    false,
                ));
            };
            let obj = ptr::with_exposed_provenance_mut::<u8>(tagged & !TAG_MASK_VALUE);
            let kind = info_type(read::<*const u8>(obj, 0));
            if kind == TYPE_BCO || kind == TYPE_PAP {
                let (arity, n_args, fun) = if kind == TYPE_PAP {
                    let fun = read::<usize>(obj, PAP_FUN);
                    let untagged = ptr::with_exposed_provenance_mut::<u8>(fun & !TAG_MASK_VALUE);
                    if info_type(read::<*const u8>(untagged, 0)) != TYPE_BCO {
                        (0, 0, ptr::null_mut())
                    } else {
                        (
                            read::<u32>(obj, PAP_ARITY) as usize,
                            read::<u32>(obj, PAP_N_ARGS) as usize,
                            untagged,
                        )
                    }
                } else {
                    (read::<u32>(obj, BCO_ARITY) as usize, 0, obj)
                };
                if !fun.is_null() && arity > 0 {
                    if kind == TYPE_PAP
                        && sp.wrapping_sub((n_args + 1) * WORD_BYTES).addr() < sp_lim.addr()
                    {
                        sp = sp.sub(2 * WORD_BYTES);
                        put_word(sp, 0, (&raw const stg_enter_info).addr());
                        put_word(sp, 1, tagged);
                        return PointerReturn::Yield(return_to_scheduler(
                            cap,
                            tso,
                            stack,
                            sp,
                            THREAD_INTERPRET_VALUE as u16,
                            STACK_OVERFLOW_VALUE,
                            true,
                        ));
                    }
                    sp = sp.add(WORD_BYTES);
                    if arity < n {
                        for i in 0..arity {
                            put_word(sp.sub(WORD_BYTES), i, word(sp, i));
                        }
                        put_word(sp, arity - 1, pointer_apply_info(n - arity).addr());
                        sp = sp.sub(WORD_BYTES);
                    } else if arity > n {
                        let pap = allocate(cap, PAP_WORDS + n_args + m);
                        write(pap, PAP_ARITY, (arity - n) as u32);
                        write(pap, PAP_N_ARGS, (n_args + m) as u32);
                        write(
                            pap,
                            PAP_FUN,
                            if kind == TYPE_PAP {
                                read::<usize>(obj, PAP_FUN)
                            } else {
                                obj.addr()
                            },
                        );
                        for i in 0..n_args {
                            write(
                                pap,
                                PAP_PAYLOAD + i * WORD_BYTES,
                                read::<usize>(obj, PAP_PAYLOAD + i * WORD_BYTES),
                            );
                        }
                        for i in 0..m {
                            write(pap, PAP_PAYLOAD + (n_args + i) * WORD_BYTES, word(sp, i));
                        }
                        write(pap, 0, &raw const stg_PAP_info);
                        sp = sp.add(m * WORD_BYTES);
                        tagged = pap.addr();
                        continue;
                    }
                    if kind == TYPE_PAP {
                        sp = sp.sub(n_args * WORD_BYTES);
                        for i in 0..n_args {
                            put_word(sp, i, read::<usize>(obj, PAP_PAYLOAD + i * WORD_BYTES));
                        }
                    }
                    return PointerReturn::Function(fun, sp);
                }
            }
            sp = sp.sub(2 * WORD_BYTES);
            put_word(sp, 0, (&raw const stg_enter_info).addr());
            put_word(sp, 1, tagged);
            return PointerReturn::Yield(return_to_scheduler(
                cap,
                tso,
                stack,
                sp,
                THREAD_RUN_GHC_VALUE as u16,
                THREAD_YIELDING_VALUE,
                false,
            ));
        }
    }
}

enum ScalarReturn {
    Continuation(*mut u8),
    Yield(*mut u8),
}

fn scalar_return_layout(frame: *const u8) -> Option<(usize, *const u8)> {
    if frame == &raw const stg_ret_v_info {
        Some((1, &raw const stg_ctoi_V_info))
    } else if frame == &raw const stg_ret_n_info {
        Some((2, &raw const stg_ctoi_R1n_info))
    } else if frame == &raw const stg_ret_f_info {
        Some((2, &raw const stg_ctoi_F1_info))
    } else if frame == &raw const stg_ret_d_info {
        Some((2, &raw const stg_ctoi_D1_info))
    } else if frame == &raw const stg_ret_l_info {
        Some((2, &raw const stg_ctoi_L1_info))
    } else {
        None
    }
}

// Note [Scalar native return frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep the return frame and the ctoi frame on the stack when entering a case
// continuation. Its first bytecodes remove these headers. A native return
// frame has one word for V and two words for N, F, D, or L on this target.
unsafe fn return_scalar(cap: *mut u8, tso: *mut u8, stack: *mut u8, sp: *mut u8) -> ScalarReturn {
    unsafe {
        let frame = word(sp, 0) as *const u8;
        let (offset, ctoi) = match scalar_return_layout(frame) {
            Some(layout) => layout,
            None => barf(c"interpretBCO: invalid scalar return frame".as_ptr()),
        };
        if word(sp, offset) != ctoi.addr() {
            return ScalarReturn::Yield(return_to_scheduler(
                cap,
                tso,
                stack,
                sp,
                THREAD_RUN_GHC_VALUE as u16,
                THREAD_YIELDING_VALUE,
                false,
            ));
        }
        let bco = word(sp, offset + 1) as *mut u8;
        if info_type(read::<*const u8>(bco, 0)) != TYPE_BCO {
            barf(c"interpretBCO: invalid scalar continuation".as_ptr());
        }
        if need_gc(cap) {
            return ScalarReturn::Yield(return_to_scheduler(
                cap,
                tso,
                stack,
                sp,
                THREAD_INTERPRET_VALUE as u16,
                HEAP_OVERFLOW_VALUE,
                true,
            ));
        }
        ScalarReturn::Continuation(bco)
    }
}

struct Code {
    instrs: *const u16,
    len: usize,
    pc: usize,
    literals: *const usize,
    ptrs: *const *mut u8,
}

impl Code {
    unsafe fn for_bco(bco: *mut u8) -> Self {
        unsafe {
            let instr_array = read::<*const u8>(bco, BCO_INSTRS);
            let literal_array = read::<*const u8>(bco, BCO_LITERALS);
            let pointer_array = read::<*const u8>(bco, BCO_PTRS);
            Self {
                instrs: instr_array.add(ARR_PAYLOAD).cast(),
                len: read::<usize>(instr_array, ARR_BYTES) / 2,
                pc: 0,
                literals: literal_array.add(ARR_PAYLOAD).cast(),
                ptrs: pointer_array.add(MUT_ARR_PAYLOAD).cast(),
            }
        }
    }

    unsafe fn next(&mut self) -> u16 {
        if self.pc >= self.len {
            unsafe { barf(c"interpretBCO: bytecode ran past instruction array".as_ptr()) }
        }
        let value = unsafe { self.instrs.add(self.pc).read_unaligned() };
        self.pc += 1;
        value
    }

    unsafe fn arg(&mut self, opcode: u16) -> usize {
        if usize::from(opcode) & BCI_FLAG_LARGE_ARGS == 0 {
            return unsafe { self.next() } as usize;
        }
        let mut value = 0usize;
        for _ in 0..4 {
            value = (value << 16) | usize::from(unsafe { self.next() });
        }
        value
    }
}

unsafe fn check_bco(
    cap: *mut u8,
    tso: *mut u8,
    stack: *mut u8,
    sp_lim: *mut u8,
    sp: *mut u8,
    bco: *mut u8,
) -> Option<*mut u8> {
    unsafe {
        let reason = if need_gc(cap) {
            HEAP_OVERFLOW_VALUE
        } else if sp
            .wrapping_sub(INTERP_STACK_CHECK_WORDS * WORD_BYTES)
            .addr()
            < sp_lim.addr()
        {
            STACK_OVERFLOW_VALUE
        } else {
            return None;
        };
        let frame = sp.sub(2 * WORD_BYTES);
        put_word(frame, 0, (&raw const stg_apply_interp_info).addr());
        put_word(frame, 1, bco.addr());
        Some(return_to_scheduler(
            cap,
            tso,
            stack,
            frame,
            THREAD_INTERPRET_VALUE as u16,
            reason,
            true,
        ))
    }
}

// Note [Bounded native bytecode entry]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The compiler build needs a real interpreter entry. This entry executes
// stack, closure construction, and scalar-return bytecodes. It reports
// unsupported operations and exits before it can change an unknown stack
// frame. Add an opcode with its full stack and scheduler transitions.
// Do not treat an unknown instruction as success.
/// Execute a BCO application that uses the supported scalar bytecodes.
///
/// # Safety
///
/// `cap` must own a running interpreted TSO and a valid STG stack.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interpretBCO(cap: *mut u8) -> *mut u8 {
    unsafe {
        let regs = cap.add(CAP_REG_OFFSET);
        let tso = read::<*mut u8>(regs, REG_CURRENT_TSO);
        let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let mut sp = read::<*mut u8>(stack, STACK_SP);
        let sp_lim = stack.add(STACK_DATA + RESERVED_STACK_WORDS_VALUE * WORD_BYTES);
        let stack_end = stack.add(
            STACK_DATA + read::<u32>(stack, STACK_SIZE) as usize * WORD_BYTES - UNDERFLOW_BYTES,
        );
        AtomicPtr::from_ptr(regs.add(REG_HP_LIM).cast())
            .store(1usize as *mut u8, Ordering::Relaxed);

        let entry = word(sp, 0) as *const u8;
        let mut bco;
        if entry == &raw const stg_apply_interp_info {
            bco = word(sp, 1) as *mut u8;
            sp = sp.add(2 * WORD_BYTES);
            if let Some(cap) = check_bco(cap, tso, stack, sp_lim, sp, bco) {
                return cap;
            }
        } else if entry == &raw const stg_ret_p_info {
            let result = word(sp, 1);
            sp = sp.add(2 * WORD_BYTES);
            match return_pointer(cap, tso, stack, sp_lim, sp, result) {
                PointerReturn::Function(next_bco, next_sp) => {
                    bco = next_bco;
                    sp = next_sp;
                    if let Some(cap) = check_bco(cap, tso, stack, sp_lim, sp, bco) {
                        return cap;
                    }
                }
                PointerReturn::Continuation(next_bco, next_sp) => {
                    bco = next_bco;
                    sp = next_sp;
                }
                PointerReturn::Yield(cap) => return cap,
            }
        } else if scalar_return_layout(entry).is_some() {
            match return_scalar(cap, tso, stack, sp) {
                ScalarReturn::Continuation(next_bco) => bco = next_bco,
                ScalarReturn::Yield(cap) => return cap,
            }
        } else {
            errorBelch(c"interpretBCO: unsupported entry frame".as_ptr());
            stg_exit(1);
        }

        let mut code = Code::for_bco(bco);
        loop {
            let opcode = code.next();
            match usize::from(opcode) & 0xff {
                BCI_STKCHECK => {
                    let words = code.arg(opcode) + 1;
                    if sp.wrapping_sub(words * WORD_BYTES).addr() < sp_lim.addr() {
                        sp = sp.sub(2 * WORD_BYTES);
                        put_word(sp, 0, (&raw const stg_apply_interp_info).addr());
                        put_word(sp, 1, bco.addr());
                        return return_to_scheduler(
                            cap,
                            tso,
                            stack,
                            sp,
                            THREAD_INTERPRET_VALUE as u16,
                            STACK_OVERFLOW_VALUE,
                            true,
                        );
                    }
                }
                BCI_PUSH_L | BCI_PUSH_LL | BCI_PUSH_LLL => {
                    let count = match usize::from(opcode) & 0xff {
                        BCI_PUSH_L => 1,
                        BCI_PUSH_LL => 2,
                        _ => 3,
                    };
                    let mut values = [0usize; 3];
                    for value in values.iter_mut().take(count) {
                        let offset = code.arg(opcode);
                        *value = stack_word(sp, stack, offset);
                    }
                    sp = sp.sub(count * WORD_BYTES);
                    for (i, value) in values.iter().take(count).enumerate() {
                        put_word(sp, count - i - 1, *value);
                    }
                }
                BCI_PUSH_G => {
                    let index = code.arg(opcode);
                    let mut tagged = code.ptrs.add(index).read_unaligned();
                    while tagged.addr() & TAG_MASK_VALUE == 0 {
                        let info = read::<*const u8>(tagged, 0);
                        match info_type(info) {
                            TYPE_IND | TYPE_IND_STATIC => {
                                tagged = AtomicPtr::from_ptr(
                                    tagged.add(IND_INDIRECTEE).cast::<*mut u8>(),
                                )
                                .load(Ordering::Acquire);
                            }
                            TYPE_CONSTR | TYPE_CONSTR_1_0 | TYPE_CONSTR_0_1 | TYPE_CONSTR_2_0
                            | TYPE_CONSTR_1_1 | TYPE_CONSTR_0_2 | TYPE_CONSTR_NOCAF => {
                                let tag = constructor_tag(info);
                                tagged = tagged.map_addr(|address| address | tag);
                                break;
                            }
                            _ => break,
                        }
                    }
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, tagged.addr());
                }
                // Note [Native bytecode return frames]
                // ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
                // An alternatives frame holds its info pointer and continuation
                // BCO. Its native return entry saves the returned value on top
                // and yields to the interpreter. An apply frame holds one info
                // pointer before its argument words.
                BCI_PUSH_ALTS_P | BCI_PUSH_ALTS_N | BCI_PUSH_ALTS_F | BCI_PUSH_ALTS_D
                | BCI_PUSH_ALTS_L | BCI_PUSH_ALTS_V => {
                    let index = code.arg(opcode);
                    let frame: *const u8 = match usize::from(opcode) & 0xff {
                        BCI_PUSH_ALTS_P => &raw const stg_ctoi_R1p_info,
                        BCI_PUSH_ALTS_N => &raw const stg_ctoi_R1n_info,
                        BCI_PUSH_ALTS_F => &raw const stg_ctoi_F1_info,
                        BCI_PUSH_ALTS_D => &raw const stg_ctoi_D1_info,
                        BCI_PUSH_ALTS_L => &raw const stg_ctoi_L1_info,
                        _ => &raw const stg_ctoi_V_info,
                    };
                    sp = sp.sub(2 * WORD_BYTES);
                    put_word(sp, 0, frame.addr());
                    put_word(sp, 1, code.ptrs.add(index).read_unaligned().addr());
                }
                BCI_PUSH_APPLY_N
                | BCI_PUSH_APPLY_V
                | BCI_PUSH_APPLY_F
                | BCI_PUSH_APPLY_D
                | BCI_PUSH_APPLY_L
                | BCI_PUSH_APPLY_P
                | BCI_PUSH_APPLY_PP
                | BCI_PUSH_APPLY_PPP
                | BCI_PUSH_APPLY_PPPP
                | BCI_PUSH_APPLY_PPPPP
                | BCI_PUSH_APPLY_PPPPPP => {
                    let frame: *const u8 = match usize::from(opcode) & 0xff {
                        BCI_PUSH_APPLY_N => &raw const stg_ap_n_info,
                        BCI_PUSH_APPLY_V => &raw const stg_ap_v_info,
                        BCI_PUSH_APPLY_F => &raw const stg_ap_f_info,
                        BCI_PUSH_APPLY_D => &raw const stg_ap_d_info,
                        BCI_PUSH_APPLY_L => &raw const stg_ap_l_info,
                        BCI_PUSH_APPLY_P => &raw const stg_ap_p_info,
                        BCI_PUSH_APPLY_PP => &raw const stg_ap_pp_info,
                        BCI_PUSH_APPLY_PPP => &raw const stg_ap_ppp_info,
                        BCI_PUSH_APPLY_PPPP => &raw const stg_ap_pppp_info,
                        BCI_PUSH_APPLY_PPPPP => &raw const stg_ap_ppppp_info,
                        _ => &raw const stg_ap_pppppp_info,
                    };
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, frame.addr());
                }
                BCI_PUSH_UBX => {
                    let first = code.arg(opcode);
                    let count = code.arg(opcode);
                    sp = sp.sub(count * WORD_BYTES);
                    for i in 0..count {
                        put_word(sp, i, code.literals.add(first + i).read_unaligned());
                    }
                }
                BCI_SLIDE => {
                    let count = code.arg(opcode);
                    let by = code.arg(opcode);
                    if sp.wrapping_add((count + by) * WORD_BYTES).addr() >= stack_end.addr() {
                        errorBelch(c"interpretBCO: cross-chunk SLIDE not yet supported".as_ptr());
                        stg_exit(1);
                    }
                    ptr::copy(sp, sp.add(by * WORD_BYTES), count * WORD_BYTES);
                    sp = sp.add(by * WORD_BYTES);
                }
                BCI_ALLOC_AP | BCI_ALLOC_AP_NOUPD => {
                    let n_payload = code.arg(opcode) as u32 as usize;
                    let ap = allocate(cap, AP_WORDS + n_payload);
                    write(ap, AP_ARITY, 0u32);
                    write(ap, AP_N_ARGS, n_payload as u32);
                    let info = if usize::from(opcode) & 0xff == BCI_ALLOC_AP {
                        &raw const stg_AP_info
                    } else {
                        &raw const stg_AP_NOUPD_info
                    };
                    write(ap, 0, info);
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, ap.addr());
                }
                BCI_ALLOC_PAP => {
                    let arity = code.arg(opcode) as u32;
                    let n_payload = code.arg(opcode) as u32 as usize;
                    let pap = allocate(cap, PAP_WORDS + n_payload);
                    write(pap, PAP_ARITY, arity);
                    write(pap, PAP_N_ARGS, n_payload as u32);
                    write(pap, 0, &raw const stg_PAP_info);
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, pap.addr());
                }
                BCI_MKAP => {
                    let stack_offset = code.arg(opcode);
                    let n_payload = code.arg(opcode) as u32 as usize;
                    let ap = stack_word(sp, stack, stack_offset) as *mut u8;
                    let fun = stack_word(sp, stack, 0) as *mut u8;
                    if read::<u32>(ap, AP_N_ARGS) as usize != n_payload
                        || info_type(read::<*const u8>(fun, 0)) != TYPE_BCO
                        || read::<usize>(fun, BCO_BITMAP) != n_payload
                    {
                        barf(c"interpretBCO: invalid MKAP".as_ptr());
                    }
                    write(ap, AP_FUN, fun);
                    for index in 0..n_payload {
                        write(
                            ap,
                            AP_PAYLOAD + index * WORD_BYTES,
                            stack_word(sp, stack, index + 1),
                        );
                    }
                    sp = sp.add((n_payload + 1) * WORD_BYTES);
                }
                BCI_MKPAP => {
                    let stack_offset = code.arg(opcode);
                    let n_payload = code.arg(opcode) as u32 as usize;
                    let pap = stack_word(sp, stack, stack_offset) as *mut u8;
                    let fun = stack_word(sp, stack, 0) as *mut u8;
                    if read::<u32>(pap, PAP_N_ARGS) as usize != n_payload
                        || info_type(read::<*const u8>(fun, 0)) != TYPE_BCO
                    {
                        barf(c"interpretBCO: invalid MKPAP".as_ptr());
                    }
                    write(pap, PAP_FUN, fun);
                    for index in 0..n_payload {
                        write(
                            pap,
                            PAP_PAYLOAD + index * WORD_BYTES,
                            stack_word(sp, stack, index + 1),
                        );
                    }
                    sp = sp.add((n_payload + 1) * WORD_BYTES);
                }
                BCI_UNPACK => {
                    let n_words = code.arg(opcode);
                    let con = ptr::with_exposed_provenance_mut::<u8>(
                        stack_word(sp, stack, 0) & !TAG_MASK_VALUE,
                    );
                    sp = sp.sub(n_words * WORD_BYTES);
                    for index in 0..n_words {
                        put_word(
                            sp,
                            index,
                            read::<usize>(con, CLOSURE_PAYLOAD + index * WORD_BYTES),
                        );
                    }
                }
                BCI_PACK => {
                    let literal_index = code.arg(opcode);
                    let n_words = code.arg(opcode);
                    let info = code.literals.add(literal_index).read_unaligned() as *const u8;
                    let n_ptrs = info.sub(INFO_PTRS_BACK).cast::<u32>().read_unaligned() as usize;
                    let n_nptrs = info.sub(INFO_NPTRS_BACK).cast::<u32>().read_unaligned() as usize;
                    if n_ptrs + n_nptrs == 0
                        || (n_ptrs + n_nptrs != n_words && !(n_ptrs == 0 && n_nptrs == 1))
                    {
                        barf(c"interpretBCO: invalid PACK layout".as_ptr());
                    }
                    let words = (CONSTR_HEADER_WORDS + n_ptrs + n_nptrs)
                        .max(CONSTR_HEADER_WORDS + MIN_PAYLOAD_WORDS);
                    let con = allocate(cap, words);
                    for index in 0..n_words {
                        write(
                            con,
                            CLOSURE_PAYLOAD + index * WORD_BYTES,
                            stack_word(sp, stack, index),
                        );
                    }
                    sp = sp.add(n_words * WORD_BYTES).sub(WORD_BYTES);
                    write(con, 0, info);
                    let tag = constructor_tag(info);
                    put_word(sp, 0, con.map_addr(|address| address | tag).addr());
                }
                BCI_SWIZZLE => {
                    let offset = code.arg(opcode);
                    let delta = code.arg(opcode) as isize;
                    let target = sp.add(offset * WORD_BYTES).cast::<usize>();
                    target.write_unaligned(target.read_unaligned().wrapping_add_signed(delta));
                }
                BCI_JMP => code.pc = code.arg(opcode),
                BCI_BCO_NAME => {
                    code.next();
                }
                BCI_RETURN_N | BCI_RETURN_F | BCI_RETURN_D | BCI_RETURN_L | BCI_RETURN_V => {
                    let frame: *const u8 = match usize::from(opcode) & 0xff {
                        BCI_RETURN_N => &raw const stg_ret_n_info,
                        BCI_RETURN_F => &raw const stg_ret_f_info,
                        BCI_RETURN_D => &raw const stg_ret_d_info,
                        BCI_RETURN_L => &raw const stg_ret_l_info,
                        _ => &raw const stg_ret_v_info,
                    };
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, frame.addr());
                    match return_scalar(cap, tso, stack, sp) {
                        ScalarReturn::Continuation(next_bco) => {
                            bco = next_bco;
                            code = Code::for_bco(bco);
                            continue;
                        }
                        ScalarReturn::Yield(cap) => return cap,
                    }
                }
                BCI_RETURN_P => {
                    let result = stack_word(sp, stack, 0);
                    sp = sp.add(WORD_BYTES);
                    match return_pointer(cap, tso, stack, sp_lim, sp, result) {
                        PointerReturn::Function(next_bco, next_sp) => {
                            bco = next_bco;
                            sp = next_sp;
                            if let Some(cap) = check_bco(cap, tso, stack, sp_lim, sp, bco) {
                                return cap;
                            }
                            code = Code::for_bco(bco);
                            continue;
                        }
                        PointerReturn::Continuation(next_bco, next_sp) => {
                            bco = next_bco;
                            sp = next_sp;
                            code = Code::for_bco(bco);
                            continue;
                        }
                        PointerReturn::Yield(cap) => return cap,
                    }
                }
                BCI_CASEFAIL => barf(c"interpretBCO: hit a CASEFAIL".as_ptr()),
                other => {
                    errorBelch(c"interpretBCO: unsupported opcode %zu".as_ptr(), other);
                    stg_exit(1);
                }
            }
        }
    }
}
