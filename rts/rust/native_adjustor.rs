use core::ffi::{c_char, c_void};
use core::mem::{MaybeUninit, offset_of, size_of};
use core::sync::atomic::{AtomicPtr, Ordering};

#[repr(C)]
struct AdjustorContext {
    hptr: *mut c_void,
    wptr: *mut c_void,
}

#[repr(C)]
struct AdjustorTemplate {
    code_start: *const u8,
    code_end: *const u8,
    context_ptr: *const *const AdjustorContext,
}

const _: () = assert!(size_of::<AdjustorTemplate>() == 3 * size_of::<*const u8>());

// The template contains fixed addresses in immutable program sections.
unsafe impl Sync for AdjustorTemplate {}

const _: () = {
    assert!(size_of::<AdjustorContext>() == 2 * size_of::<*mut c_void>());
    assert!(offset_of!(AdjustorContext, wptr) == size_of::<*mut c_void>());
};

static SIMPLE_POOL: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());
static COMPLEX_POOL: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

// Note [Native adjustor templates]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The assembly below describes code that AdjustorPool copies into executable
// memory. The pool retains the template descriptor for later copies.
// Keep each context slot inside the copied code and align it to eight bytes.
unsafe extern "C" {
    static simple_ccall_adjustor: u8;
    static simple_ccall_adjustor_context: u8;
    static simple_ccall_adjustor_end: u8;
    static complex_ccall_adjustor: u8;
    static complex_ccall_adjustor_context: u8;
    static complex_ccall_adjustor_end: u8;
    fn new_adjustor_pool_from_template(template: *const AdjustorTemplate) -> *mut c_void;
    fn alloc_adjustor(pool: *mut c_void, context: *const AdjustorContext) -> *mut c_void;
    fn free_adjustor(adjustor: *mut c_void, context: *mut AdjustorContext);
    fn freeStablePtr(handle: *mut c_void);
}

#[unsafe(no_mangle)]
static simple_ccall_adjustor_template: AdjustorTemplate = AdjustorTemplate {
    code_start: &raw const simple_ccall_adjustor,
    code_end: &raw const simple_ccall_adjustor_end,
    context_ptr: (&raw const simple_ccall_adjustor_context).cast(),
};

#[unsafe(no_mangle)]
static complex_ccall_adjustor_template: AdjustorTemplate = AdjustorTemplate {
    code_start: &raw const complex_ccall_adjustor,
    code_end: &raw const complex_ccall_adjustor_end,
    context_ptr: (&raw const complex_ccall_adjustor_context).cast(),
};

core::arch::global_asm!(
    r#"
    .section .data
    .globl simple_ccall_adjustor
simple_ccall_adjustor:
    movq %r8, %r9
    movq %rcx, %r8
    movq %rdx, %rcx
    movq %rsi, %rdx
    movq %rdi, %rsi
    movq simple_ccall_context_local(%rip), %rax
    movq 0(%rax), %rdi
    jmp *8(%rax)

    .balign 8
    .globl simple_ccall_adjustor_context
simple_ccall_adjustor_context:
simple_ccall_context_local:
    .quad 0
    .globl simple_ccall_adjustor_end
simple_ccall_adjustor_end:

    .globl complex_ccall_adjustor
complex_ccall_adjustor:
    pushq %r9
    pushq complex_ccall_ret_code_ptr(%rip)
    movq %r8, %r9
    movq %rcx, %r8
    movq %rdx, %rcx
    movq %rsi, %rdx
    movq %rdi, %rsi
    movq complex_ccall_context_local(%rip), %rax
    movq 0(%rax), %rdi
    jmp *8(%rax)

    .balign 8
complex_ccall_ret_code_ptr:
    .quad complex_ccall_ret_code
    .globl complex_ccall_adjustor_context
complex_ccall_adjustor_context:
complex_ccall_context_local:
    .quad 0
    .globl complex_ccall_adjustor_end
complex_ccall_adjustor_end:

    .text
complex_ccall_ret_code:
    addq $8, %rsp
    retq
"#,
    options(att_syntax)
);

unsafe fn needs_stack_slot(types: *const c_char) -> bool {
    let mut index = 0;
    let mut integer_args = 0;
    loop {
        let code = unsafe { *types.add(index) };
        if code == 0 {
            return false;
        }
        if code != b'f' as c_char && code != b'd' as c_char {
            integer_args += 1;
            if integer_args == 6 {
                return true;
            }
        }
        index += 1;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn initAdjustors() {
    unsafe {
        let simple = new_adjustor_pool_from_template(&raw const simple_ccall_adjustor_template);
        SIMPLE_POOL.store(simple, Ordering::Release);
        let complex = new_adjustor_pool_from_template(&raw const complex_ccall_adjustor_template);
        COMPLEX_POOL.store(complex, Ordering::Release);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn createAdjustor(
    hptr: *mut c_void,
    wptr: *mut c_void,
    types: *const c_char,
) -> *mut c_void {
    let context = AdjustorContext { hptr, wptr };
    let pool = if unsafe { needs_stack_slot(types) } {
        COMPLEX_POOL.load(Ordering::Acquire)
    } else {
        SIMPLE_POOL.load(Ordering::Acquire)
    };
    unsafe { alloc_adjustor(pool, &context) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn freeHaskellFunctionPtr(adjustor: *mut c_void) {
    unsafe {
        let mut context = MaybeUninit::<AdjustorContext>::uninit();
        free_adjustor(adjustor, context.as_mut_ptr());
        freeStablePtr(context.assume_init().hptr);
    }
}
