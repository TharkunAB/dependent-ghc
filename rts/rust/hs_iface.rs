use core::ffi::c_void;
use core::ptr::null_mut;

// See Note [RTS/ghc-internal interface] in RtsToHsIface.c.
#[unsafe(export_name = "ghc_hs_iface")]
pub static mut GHC_HS_IFACE: *mut c_void = null_mut();

// Match the native HsIface field order in rts/include/rts/RtsToHsIface.h.
pub(super) const CZH_INFO: usize = 27;
pub(super) const IZH_INFO: usize = 28;
pub(super) const PTR_INFO: usize = 35;
pub(super) const I32_INFO: usize = 39;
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
