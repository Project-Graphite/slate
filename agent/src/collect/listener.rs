use std::ffi::c_void;
use windows::Win32::Foundation::{E_NOINTERFACE, S_OK};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface};

pub const fn base<T: Interface>() -> IUnknown_Vtbl {
    IUnknown_Vtbl {
        QueryInterface: query::<T>,
        AddRef: held,
        Release: held,
    }
}

pub fn listener<T: Interface>(table: &'static &'static T::Vtable) -> T {
    unsafe { T::from_raw((&raw const *table).cast_mut().cast()) }
}

unsafe extern "system" fn query<T: Interface>(
    this: *mut c_void,
    wanted: *const GUID,
    found: *mut *mut c_void,
) -> HRESULT {
    unsafe {
        if *wanted == IUnknown::IID || *wanted == T::IID {
            *found = this;
            S_OK
        } else {
            *found = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }
}

unsafe extern "system" fn held(_: *mut c_void) -> u32 {
    1
}
