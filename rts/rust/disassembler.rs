use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn debugBelch(format: *const c_char, ...);
}

core::arch::global_asm!(".hidden ghc_rust_disassemble");

/// Print a bytecode object's instruction and pointer arrays.
///
/// # Safety
///
/// The arrays must contain `nbcs` instructions and `n_ptrs` pointers.
/// `bco` and `decode` must remain valid while decoding. The debug message
/// hook must be initialized. See Note [Rust disassembler traversal] in
/// Disassembler.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_disassemble(
    bco: *mut c_void,
    instrs: *const u16,
    nbcs: u32,
    ptrs: *const *mut c_void,
    n_ptrs: usize,
    decode: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
) {
    unsafe { debugBelch(c"BCO\n".as_ptr()) };
    let mut pc = 0_u32;
    while pc < nbcs {
        unsafe {
            debugBelch(c"\t%2d:  ".as_ptr(), pc as c_int);
            pc = decode(bco, pc as c_int) as u32;
        }
    }

    unsafe { debugBelch(c"INSTRS:\n   ".as_ptr()) };
    let mut remaining = 16;
    for i in 0..nbcs {
        unsafe { debugBelch(c"%3d ".as_ptr(), instrs.add(i as usize).read() as c_int) };
        remaining -= 1;
        if remaining == 0 {
            remaining = 16;
            unsafe { debugBelch(c"\n   ".as_ptr()) };
        }
    }
    unsafe { debugBelch(c"\n".as_ptr()) };

    unsafe { debugBelch(c"PTRS:\n   ".as_ptr()) };
    remaining = 8;
    for i in 0..n_ptrs {
        unsafe { debugBelch(c"%8p ".as_ptr(), ptrs.add(i).read()) };
        remaining -= 1;
        if remaining == 0 {
            remaining = 8;
            unsafe { debugBelch(c"\n   ".as_ptr()) };
        }
    }
    unsafe {
        debugBelch(c"\n".as_ptr());
        debugBelch(c"\n".as_ptr());
    }
}
