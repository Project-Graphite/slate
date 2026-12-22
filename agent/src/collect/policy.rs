use std::ffi::c_void;
use std::mem::transmute_copy;
use windows::Win32::Media::Audio::{EDataFlow, ERole, eConsole, eMultimedia, eRender};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{GUID, HRESULT, HSTRING, IInspectable, IInspectable_Vtbl, Interface, Result};

const FACTORY: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
const PREFIX: &str = r"\\?\SWD#MMDEVAPI#";
const RENDER: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";

#[repr(C)]
struct FactoryVtbl {
    base: IInspectable_Vtbl,
    unused: [usize; 19],
    set: unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut c_void) -> HRESULT,
    get: unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut HSTRING) -> HRESULT,
}

pub struct Policy {
    factory: IInspectable,
}

impl Policy {
    pub fn new() -> Result<Self> {
        let class = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        let activation: IInspectable = unsafe { RoGetActivationFactory(&class)? };
        let mut raw: *mut c_void = std::ptr::null_mut();
        unsafe {
            activation.query(&FACTORY, &mut raw).ok()?;
            Ok(Self {
                factory: IInspectable::from_raw(raw),
            })
        }
    }

    fn table(&self) -> &FactoryVtbl {
        unsafe { &**self.factory.as_raw().cast::<*const FactoryVtbl>() }
    }

    pub fn output(&self, process: u32) -> Option<String> {
        let mut path = HSTRING::new();
        unsafe {
            (self.table().get)(
                self.factory.as_raw(),
                process,
                eRender,
                eMultimedia,
                &mut path,
            )
        }
        .ok()
        .ok()?;
        device(&path.to_string_lossy())
    }

    pub fn set_output(&self, process: u32, device: &str) -> Result<()> {
        let path = if device.is_empty() {
            HSTRING::new()
        } else {
            HSTRING::from(format!("{PREFIX}{device}{RENDER}"))
        };
        for role in [eConsole, eMultimedia] {
            unsafe {
                (self.table().set)(
                    self.factory.as_raw(),
                    process,
                    eRender,
                    role,
                    transmute_copy(&path),
                )
            }
            .ok()?;
        }
        Ok(())
    }
}

fn device(path: &str) -> Option<String> {
    Some(path.strip_prefix(PREFIX)?.split_once("#{")?.0.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_named_by_its_id_inside_the_path() {
        assert_eq!(
            device(&format!("{PREFIX}{{0.0.0.00000000}}.{{ab}}{RENDER}")),
            Some("{0.0.0.00000000}.{ab}".to_owned())
        );
        assert_eq!(device(""), None);
    }
}
