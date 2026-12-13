use core::ffi::{c_char, c_int, c_uint, c_void};

unsafe extern "C" {
    fn barf(format: *const c_char, ...) -> !;
    fn errorBelch(format: *const c_char, ...);
    fn fprintf(stream: *mut c_void, format: *const c_char, ...) -> c_int;
    fn vfprintf(stream: *mut c_void, format: *const c_char, args: *mut c_void) -> c_int;
    fn fflush(stream: *mut c_void) -> c_int;
    fn strerror(code: c_int) -> *const c_char;
    fn __errno_location() -> *mut c_int;
    fn stg_exit(code: c_int) -> !;
    fn abort() -> !;
    static mut stderr: *mut c_void;
    static mut prog_name: *mut c_char;
    static mut prog_argv: *mut *mut c_char;
}

type Message = unsafe extern "C" fn(*const c_char, *mut c_void);
type DebugMessage = unsafe extern "C" fn(*const c_char, *mut c_void) -> c_int;

#[unsafe(no_mangle)]
static mut fatalInternalErrorFn: Message = rtsFatalInternalErrorFn;
#[unsafe(no_mangle)]
static mut errorMsgFn: Message = rtsErrorMsgFn;
#[unsafe(no_mangle)]
static mut sysErrorMsgFn: Message = rtsSysErrorMsgFn;
#[unsafe(no_mangle)]
static mut debugMsgFn: DebugMessage = rtsDebugMsgFn;

// Note [Native variadic diagnostics]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Stable Rust cannot define C variadic functions. The x86-64 entries below
// save the incoming argument registers in a SysV va_list. Rust passes that
// list to the selected message hook. The C RTS keeps its own message code.
core::arch::global_asm!(
    r#"
    .text
    .globl barf
    .type barf, @function
barf:
    movq vbarf@GOTPCREL(%rip), %r11
    jmp .Lrts_va_common
    .size barf, .-barf

    .globl errorBelch
    .type errorBelch, @function
errorBelch:
    movq verrorBelch@GOTPCREL(%rip), %r11
    jmp .Lrts_va_common
    .size errorBelch, .-errorBelch

    .globl sysErrorBelch
    .type sysErrorBelch, @function
sysErrorBelch:
    movq vsysErrorBelch@GOTPCREL(%rip), %r11
    jmp .Lrts_va_common
    .size sysErrorBelch, .-sysErrorBelch

    .globl debugBelch
    .type debugBelch, @function
debugBelch:
    movq vdebugBelch@GOTPCREL(%rip), %r11
    jmp .Lrts_va_common
    .size debugBelch, .-debugBelch

.Lrts_va_common:
    subq $216, %rsp
    movq %rdi, 0(%rsp)
    movq %rsi, 8(%rsp)
    movq %rdx, 16(%rsp)
    movq %rcx, 24(%rsp)
    movq %r8, 32(%rsp)
    movq %r9, 40(%rsp)
    movdqu %xmm0, 48(%rsp)
    movdqu %xmm1, 64(%rsp)
    movdqu %xmm2, 80(%rsp)
    movdqu %xmm3, 96(%rsp)
    movdqu %xmm4, 112(%rsp)
    movdqu %xmm5, 128(%rsp)
    movdqu %xmm6, 144(%rsp)
    movdqu %xmm7, 160(%rsp)
    movl $8, 176(%rsp)
    movl $48, 180(%rsp)
    leaq 224(%rsp), %rax
    movq %rax, 184(%rsp)
    movq %rsp, 192(%rsp)
    leaq 176(%rsp), %rsi
    call *%r11
    addq $216, %rsp
    retq
"#,
    options(att_syntax)
);

#[unsafe(no_mangle)]
unsafe extern "C" fn vbarf(format: *const c_char, args: *mut c_void) -> ! {
    unsafe {
        fatalInternalErrorFn(format, args);
        stg_exit(254)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn verrorBelch(format: *const c_char, args: *mut c_void) {
    unsafe { errorMsgFn(format, args) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vsysErrorBelch(format: *const c_char, args: *mut c_void) {
    unsafe { sysErrorMsgFn(format, args) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn vdebugBelch(format: *const c_char, args: *mut c_void) -> c_int {
    unsafe { debugMsgFn(format, args) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsFatalInternalErrorFn(format: *const c_char, args: *mut c_void) {
    unsafe {
        let stream = stderr;
        if !prog_argv.is_null() && !prog_name.is_null() {
            fprintf(stream, c"%s: internal error: ".as_ptr(), prog_name);
        } else {
            fprintf(stream, c"internal error: ".as_ptr());
        }
        vfprintf(stream, format, args);
        fprintf(stream, c"\n".as_ptr());
        fflush(stream);
        abort()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsErrorMsgFn(format: *const c_char, args: *mut c_void) {
    unsafe {
        let stream = stderr;
        if !prog_name.is_null() {
            fprintf(stream, c"%s: ".as_ptr(), prog_name);
        }
        vfprintf(stream, format, args);
        fprintf(stream, c"\n".as_ptr());
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsSysErrorMsgFn(format: *const c_char, args: *mut c_void) {
    unsafe {
        let code = *__errno_location();
        let stream = stderr;
        if !prog_argv.is_null() && !prog_name.is_null() {
            fprintf(stream, c"%s: ".as_ptr(), prog_name);
        }
        vfprintf(stream, format, args);
        let message = strerror(code);
        if message.is_null() {
            fprintf(stream, c"\n".as_ptr());
        } else {
            fprintf(stream, c": %s\n".as_ptr(), message);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsDebugMsgFn(format: *const c_char, args: *mut c_void) -> c_int {
    unsafe {
        let stream = stderr;
        let written = vfprintf(stream, format, args);
        fflush(stream);
        written
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsBadAlignmentBarf() -> ! {
    unsafe { barf(c"Encountered incorrectly aligned pointer. This can't be good.".as_ptr()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsOutOfBoundsAccess() -> ! {
    unsafe { barf(c"Encountered out of bounds array access.".as_ptr()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rtsMemcpyRangeOverlap() -> ! {
    unsafe {
        barf(c"Encountered overlapping source/destination ranges in a memcpy-using op.".as_ptr())
    }
}

/// Print the default allocation failure message to the supplied C stream.
///
/// # Safety
///
/// The caller must pass a valid C stream and a terminated message string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_malloc_fail_hook(
    request_size: usize,
    message: *const c_char,
    stream: *mut c_void,
) {
    unsafe {
        fprintf(
            stream,
            c"malloc: failed on request for %lu bytes; message: %s\n".as_ptr(),
            request_size,
            message,
        );
    }
}

/// Print the default stack overflow message and its enabled suggestion.
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_stack_overflow_hook(
    stack_size: usize,
    suggestions: c_int,
    all_options: c_int,
) {
    unsafe {
        errorBelch(
            c"Stack space overflow: current size %lu bytes.".as_ptr(),
            stack_size,
        );
        if suggestions != 0 {
            if all_options != 0 {
                errorBelch(c"Use `+RTS -Ksize -RTS' to increase it.".as_ptr());
            } else {
                errorBelch(
                    c"Relink with -rtsopts and use `+RTS -Ksize -RTS' to increase it.".as_ptr(),
                );
            }
        }
    }
}

/// Print the default heap exhaustion message and its enabled suggestion.
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_out_of_heap_hook(
    heap_size: usize,
    suggestions: c_int,
    all_options: c_int,
) {
    unsafe {
        if heap_size == 0 {
            errorBelch(c"Out of memory\n".as_ptr());
        } else {
            errorBelch(c"Heap exhausted;".as_ptr());
            errorBelch(
                c"Current maximum heap size is %lu bytes (%lu MB).".as_ptr(),
                heap_size,
                heap_size / (1024 * 1024),
            );
            if suggestions != 0 {
                if all_options != 0 {
                    errorBelch(c"Use `+RTS -M<size>' to increase it.".as_ptr());
                } else {
                    errorBelch(
                        c"Relink with -rtsopts and use `+RTS -M<size>' to increase it.".as_ptr(),
                    );
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn sbarf(message: *const c_char) -> ! {
    unsafe { barf(c"%s".as_ptr(), message) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pbarf(format: *const c_char, ptr: *mut c_void) -> ! {
    unsafe { barf(format, ptr) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ssbarf(format: *const c_char, message: *const c_char) -> ! {
    unsafe { barf(format, message) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _assertFail(filename: *const c_char, line: c_uint) -> ! {
    unsafe {
        barf(
            c"ASSERTION FAILED: file %s, line %u\n".as_ptr(),
            filename,
            line,
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _warnFail(filename: *const c_char, line: c_uint) {
    unsafe {
        errorBelch(
            c"ASSERTION FAILED: file %s, line %u\n".as_ptr(),
            filename,
            line,
        )
    };
}
