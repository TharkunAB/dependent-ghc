use core::ffi::c_void;
use core::ptr::null_mut;

// See Note [RTS/ghc-internal interface] in RtsToHsIface.c.
#[unsafe(export_name = "ghc_hs_iface")]
pub static mut GHC_HS_IFACE: *mut c_void = null_mut();

// Match the native HsIface field order in rts/include/rts/RtsToHsIface.h.
pub(super) const UNIT_CLOSURE: usize = 3;
pub(super) const TRUE_CLOSURE: usize = 4;
pub(super) const FALSE_CLOSURE: usize = 5;
pub(super) const UNPACK_CSTRING_CLOSURE: usize = 6;
pub(super) const CZH_INFO: usize = 27;
pub(super) const IZH_INFO: usize = 28;
pub(super) const FZH_INFO: usize = 29;
pub(super) const DZH_INFO: usize = 30;
pub(super) const WZH_INFO: usize = 31;
pub(super) const PTR_INFO: usize = 35;
pub(super) const FUN_PTR_INFO: usize = 36;
pub(super) const I8_INFO: usize = 37;
pub(super) const I16_INFO: usize = 38;
pub(super) const I32_INFO: usize = 39;
pub(super) const I64_INFO: usize = 40;
pub(super) const W8_INFO: usize = 41;
pub(super) const W16_INFO: usize = 42;
pub(super) const W32_INFO: usize = 43;
pub(super) const W64_INFO: usize = 44;
pub(super) const STABLE_PTR_INFO: usize = 45;

/// Read a constructor info pointer after ghc-internal registers HsIface.
///
/// # Safety
/// The interface must be initialized and `index` must name a native field.
pub(super) unsafe fn info(index: usize) -> *const c_void {
    unsafe {
        let iface = core::ptr::read_volatile(&raw const GHC_HS_IFACE);
        iface.cast::<*const c_void>().add(index).read()
    }
}

/// Read a closure pointer after ghc-internal registers HsIface.
///
/// # Safety
/// The interface must be initialized and `index` must name a closure field.
pub(super) unsafe fn closure(index: usize) -> *mut c_void {
    unsafe { info(index).cast_mut() }
}
