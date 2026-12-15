use core::ffi::c_char;

// See Note [Rust closure type names] in Printer.c.
core::arch::global_asm!(
    ".hidden closure_type_names\n.hidden ghc_rust_closure_type_name\n.hidden ghc_rust_copy_closure_type_name"
);

#[unsafe(export_name = "closure_type_names")]
pub static mut CLOSURE_TYPE_NAMES: [*const c_char; 66] = [
    c"INVALID_OBJECT".as_ptr(),                  // 0 INVALID_OBJECT
    c"CONSTR".as_ptr(),                          // 1 CONSTR
    c"CONSTR_1_0".as_ptr(),                      // 2 CONSTR_1_0
    c"CONSTR_0_1".as_ptr(),                      // 3 CONSTR_0_1
    c"CONSTR_2_0".as_ptr(),                      // 4 CONSTR_2_0
    c"CONSTR_1_1".as_ptr(),                      // 5 CONSTR_1_1
    c"CONSTR_0_2".as_ptr(),                      // 6 CONSTR_0_2
    c"CONSTR_NOCAF".as_ptr(),                    // 7 CONSTR_NOCAF
    c"FUN".as_ptr(),                             // 8 FUN
    c"FUN_1_0".as_ptr(),                         // 9 FUN_1_0
    c"FUN_0_1".as_ptr(),                         // 10 FUN_0_1
    c"FUN_2_0".as_ptr(),                         // 11 FUN_2_0
    c"FUN_1_1".as_ptr(),                         // 12 FUN_1_1
    c"FUN_0_2".as_ptr(),                         // 13 FUN_0_2
    c"FUN_STATIC".as_ptr(),                      // 14 FUN_STATIC
    c"THUNK".as_ptr(),                           // 15 THUNK
    c"THUNK_1_0".as_ptr(),                       // 16 THUNK_1_0
    c"THUNK_0_1".as_ptr(),                       // 17 THUNK_0_1
    c"THUNK_2_0".as_ptr(),                       // 18 THUNK_2_0
    c"THUNK_1_1".as_ptr(),                       // 19 THUNK_1_1
    c"THUNK_0_2".as_ptr(),                       // 20 THUNK_0_2
    c"THUNK_STATIC".as_ptr(),                    // 21 THUNK_STATIC
    c"THUNK_SELECTOR".as_ptr(),                  // 22 THUNK_SELECTOR
    c"BCO".as_ptr(),                             // 23 BCO
    c"AP".as_ptr(),                              // 24 AP
    c"PAP".as_ptr(),                             // 25 PAP
    c"AP_STACK".as_ptr(),                        // 26 AP_STACK
    c"IND".as_ptr(),                             // 27 IND
    c"IND_STATIC".as_ptr(),                      // 28 IND_STATIC
    c"RET_BCO".as_ptr(),                         // 29 RET_BCO
    c"RET_SMALL".as_ptr(),                       // 30 RET_SMALL
    c"RET_BIG".as_ptr(),                         // 31 RET_BIG
    c"RET_FUN".as_ptr(),                         // 32 RET_FUN
    c"UPDATE_FRAME".as_ptr(),                    // 33 UPDATE_FRAME
    c"CATCH_FRAME".as_ptr(),                     // 34 CATCH_FRAME
    c"UNDERFLOW_FRAME".as_ptr(),                 // 35 UNDERFLOW_FRAME
    c"STOP_FRAME".as_ptr(),                      // 36 STOP_FRAME
    c"BLOCKING_QUEUE".as_ptr(),                  // 37 BLOCKING_QUEUE
    c"BLACKHOLE".as_ptr(),                       // 38 BLACKHOLE
    c"MVAR_CLEAN".as_ptr(),                      // 39 MVAR_CLEAN
    c"MVAR_DIRTY".as_ptr(),                      // 40 MVAR_DIRTY
    c"TVAR".as_ptr(),                            // 41 TVAR
    c"ARR_WORDS".as_ptr(),                       // 42 ARR_WORDS
    c"MUT_ARR_PTRS_CLEAN".as_ptr(),              // 43 MUT_ARR_PTRS_CLEAN
    c"MUT_ARR_PTRS_DIRTY".as_ptr(),              // 44 MUT_ARR_PTRS_DIRTY
    c"MUT_ARR_PTRS_FROZEN_DIRTY".as_ptr(),       // 45 MUT_ARR_PTRS_FROZEN_DIRTY
    c"MUT_ARR_PTRS_FROZEN_CLEAN".as_ptr(),       // 46 MUT_ARR_PTRS_FROZEN_CLEAN
    c"MUT_VAR_CLEAN".as_ptr(),                   // 47 MUT_VAR_CLEAN
    c"MUT_VAR_DIRTY".as_ptr(),                   // 48 MUT_VAR_DIRTY
    c"WEAK".as_ptr(),                            // 49 WEAK
    c"PRIM".as_ptr(),                            // 50 PRIM
    c"MUT_PRIM".as_ptr(),                        // 51 MUT_PRIM
    c"TSO".as_ptr(),                             // 52 TSO
    c"STACK".as_ptr(),                           // 53 STACK
    c"TREC_CHUNK".as_ptr(),                      // 54 TREC_CHUNK
    c"ATOMICALLY_FRAME".as_ptr(),                // 55 ATOMICALLY_FRAME
    c"CATCH_RETRY_FRAME".as_ptr(),               // 56 CATCH_RETRY_FRAME
    c"CATCH_STM_FRAME".as_ptr(),                 // 57 CATCH_STM_FRAME
    c"WHITEHOLE".as_ptr(),                       // 58 WHITEHOLE
    c"SMALL_MUT_ARR_PTRS_CLEAN".as_ptr(),        // 59 SMALL_MUT_ARR_PTRS_CLEAN
    c"SMALL_MUT_ARR_PTRS_DIRTY".as_ptr(),        // 60 SMALL_MUT_ARR_PTRS_DIRTY
    c"SMALL_MUT_ARR_PTRS_FROZEN_DIRTY".as_ptr(), // 61 SMALL_MUT_ARR_PTRS_FROZEN_DIRTY
    c"SMALL_MUT_ARR_PTRS_FROZEN_CLEAN".as_ptr(), // 62 SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
    c"COMPACT_NFDATA".as_ptr(),                  // 63 COMPACT_NFDATA
    c"CONTINUATION".as_ptr(),                    // 64 CONTINUATION
    c"ANN_FRAME".as_ptr(),                       // 65 ANN_FRAME
];

/// Select a closure type name by its numeric tag.
///
/// # Safety
///
/// `type_index` must be a valid closure type. See Note [Rust closure type names]
/// in Printer.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_closure_type_name(type_index: u32) -> *const c_char {
    unsafe {
        (&raw const CLOSURE_TYPE_NAMES)
            .cast::<*const c_char>()
            .add(type_index as usize)
            .read()
    }
}

/// Copy a closure type name and its terminator to the caller's buffer.
///
/// # Safety
///
/// `type_index` must be valid. `res` must have room for the name and its
/// terminator. See Note [Rust closure type names] in Printer.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_closure_type_name(type_index: u32, mut res: *mut c_char) {
    let mut name = unsafe { ghc_rust_closure_type_name(type_index) };
    loop {
        let byte = unsafe { name.read() };
        unsafe { res.write(byte) };
        if byte == 0 {
            break;
        }
        name = unsafe { name.add(1) };
        res = unsafe { res.add(1) };
    }
}
