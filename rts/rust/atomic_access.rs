use core::ptr::with_exposed_provenance_mut;
use core::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

macro_rules! atomic_access {
    ($read:ident, $write:ident, $atomic:ty, $value:ty, $result:ty) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $read(address: usize) -> $result {
            unsafe {
                <$atomic>::from_ptr(with_exposed_provenance_mut::<$value>(address))
                    .load(Ordering::SeqCst) as $result
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $write(address: usize, value: $result) {
            unsafe {
                <$atomic>::from_ptr(with_exposed_provenance_mut::<$value>(address))
                    .store(value as $value, Ordering::SeqCst);
            }
        }
    };
}

atomic_access!(hs_atomicread8, hs_atomicwrite8, AtomicU8, u8, usize);
atomic_access!(hs_atomicread16, hs_atomicwrite16, AtomicU16, u16, usize);
atomic_access!(hs_atomicread32, hs_atomicwrite32, AtomicU32, u32, usize);
atomic_access!(hs_atomicread64, hs_atomicwrite64, AtomicU64, u64, u64);
