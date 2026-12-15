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
    static stg_AP_info: u8;
    static stg_AP_NOUPD_info: u8;
    static stg_PAP_info: u8;
    static stg_ret_p_info: u8;
    static stg_ret_n_info: u8;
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

struct Code {
    instrs: *const u16,
    len: usize,
    pc: usize,
    literals: *const usize,
    ptrs: *const *mut u8,
}

impl Code {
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

        if word(sp, 0) != (&raw const stg_apply_interp_info).addr() {
            errorBelch(c"interpretBCO: unsupported entry frame".as_ptr());
            stg_exit(1);
        }
        let bco = word(sp, 1) as *mut u8;
        sp = sp.add(2 * WORD_BYTES);
        if need_gc(cap) {
            sp = sp.sub(2 * WORD_BYTES);
            put_word(sp, 0, (&raw const stg_apply_interp_info).addr());
            put_word(sp, 1, bco.addr());
            return return_to_scheduler(
                cap,
                tso,
                stack,
                sp,
                THREAD_INTERPRET_VALUE as u16,
                HEAP_OVERFLOW_VALUE,
                true,
            );
        }
        if sp
            .wrapping_sub(INTERP_STACK_CHECK_WORDS * WORD_BYTES)
            .addr()
            < sp_lim.addr()
        {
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

        let instr_array = read::<*const u8>(bco, BCO_INSTRS);
        let literal_array = read::<*const u8>(bco, BCO_LITERALS);
        let pointer_array = read::<*const u8>(bco, BCO_PTRS);
        let mut code = Code {
            instrs: instr_array.add(ARR_PAYLOAD).cast(),
            len: read::<usize>(instr_array, ARR_BYTES) / 2,
            pc: 0,
            literals: literal_array.add(ARR_PAYLOAD).cast(),
            ptrs: pointer_array.add(MUT_ARR_PAYLOAD).cast(),
        };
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
                BCI_RETURN_N => {
                    sp = sp.sub(WORD_BYTES);
                    put_word(sp, 0, (&raw const stg_ret_n_info).addr());
                    return return_to_scheduler(
                        cap,
                        tso,
                        stack,
                        sp,
                        THREAD_RUN_GHC_VALUE as u16,
                        THREAD_YIELDING_VALUE,
                        false,
                    );
                }
                BCI_RETURN_P => {
                    let result = stack_word(sp, stack, 0);
                    sp = sp.add(WORD_BYTES);
                    sp = sp.sub(2 * WORD_BYTES);
                    put_word(sp, 0, (&raw const stg_ret_p_info).addr());
                    put_word(sp, 1, result);
                    return return_to_scheduler(
                        cap,
                        tso,
                        stack,
                        sp,
                        THREAD_RUN_GHC_VALUE as u16,
                        THREAD_YIELDING_VALUE,
                        false,
                    );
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
