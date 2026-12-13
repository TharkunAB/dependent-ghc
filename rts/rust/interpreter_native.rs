#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("INTERPRETER_NATIVE_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8);

unsafe extern "C" {
    static stg_apply_interp_info: u8;
    static stg_ret_p_info: u8;
    static stg_ret_n_info: u8;
    static mut g0: *mut u8;
    static large_alloc_lim: usize;
    fn getNewNursery(cap: *mut u8) -> bool;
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
// stack and scalar-return bytecodes. It reports unsupported operations and
// exits before it can change an unknown stack frame. Add an opcode with its
// full stack and scheduler transitions; do not treat an unknown instruction
// as success.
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
        let mut code = Code {
            instrs: instr_array.add(ARR_PAYLOAD).cast(),
            len: read::<usize>(instr_array, ARR_BYTES) / 2,
            pc: 0,
            literals: literal_array.add(ARR_PAYLOAD).cast(),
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
                        let source = sp.wrapping_add(offset * WORD_BYTES);
                        if source.addr() >= stack_end.addr() {
                            errorBelch(
                                c"interpretBCO: cross-chunk PUSH_L not yet supported".as_ptr(),
                            );
                            stg_exit(1);
                        }
                        *value = source.cast::<usize>().read_unaligned();
                    }
                    sp = sp.sub(count * WORD_BYTES);
                    for (i, value) in values.iter().take(count).enumerate() {
                        put_word(sp, count - i - 1, *value);
                    }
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
                    let result = word(sp, 0);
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
