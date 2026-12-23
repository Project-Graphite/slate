use super::cards::Card;
use std::ffi::{c_int, c_void};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Memory::{GetProcessHeap, HEAP_ZERO_MEMORY, HeapAlloc};
use windows::core::{s, w};

type Context = *mut c_void;

const ADAPTER_BYTES: usize = 1572;
const BUS_AT: usize = 264;
const SENSORS: usize = 256;

pub struct Amd {
    library: HMODULE,
    context: Context,
    adapters: Vec<(u32, c_int)>,
}

unsafe impl Send for Amd {}

impl Drop for Amd {
    fn drop(&mut self) {
        unsafe {
            if let Some(found) = GetProcAddress(self.library, s!("ADL2_Main_Control_Destroy")) {
                let destroy: extern "system" fn(Context) -> c_int = std::mem::transmute(found);
                destroy(self.context);
            }
            let _ = FreeLibrary(self.library);
        }
    }
}

unsafe extern "system" fn lend(size: c_int) -> *mut c_void {
    match unsafe { GetProcessHeap() } {
        Ok(heap) => unsafe { HeapAlloc(heap, HEAP_ZERO_MEMORY, size as usize) },
        Err(_) => std::ptr::null_mut(),
    }
}

impl Amd {
    pub fn open() -> Option<Self> {
        unsafe {
            let library =
                LoadLibraryExW(w!("atiadlxx.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let create: extern "system" fn(
                unsafe extern "system" fn(c_int) -> *mut c_void,
                c_int,
                *mut Context,
            ) -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("ADL2_Main_Control_Create"))?);
            let count: extern "system" fn(Context, *mut c_int) -> c_int = std::mem::transmute(
                GetProcAddress(library, s!("ADL2_Adapter_NumberOfAdapters_Get"))?,
            );
            let list: extern "system" fn(Context, *mut u8, c_int) -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("ADL2_Adapter_AdapterInfo_Get"))?);
            let mut context = std::ptr::null_mut();
            let mut found = 0;
            if create(lend, 1, &mut context) != 0
                || count(context, &mut found) != 0
                || !(1..=256).contains(&found)
            {
                return None;
            }
            let mut about = vec![0u8; found as usize * ADAPTER_BYTES];
            if list(context, about.as_mut_ptr(), about.len() as c_int) != 0 {
                return None;
            }
            Some(Self {
                library,
                context,
                adapters: listed(&about),
            })
        }
    }

    pub fn fill(&self, bus: u32, card: &mut Card) {
        let Some(&(_, index)) = self.adapters.iter().find(|adapter| adapter.0 == bus) else {
            return;
        };
        let mut log = [0; 1 + SENSORS * 2];
        log[0] = size_of_val(&log) as c_int;
        unsafe {
            let Some(found) = GetProcAddress(self.library, s!("ADL2_New_QueryPMLogData_Get"))
            else {
                return;
            };
            let ask: extern "system" fn(Context, c_int, *mut c_int) -> c_int =
                std::mem::transmute(found);
            if ask(self.context, index, log.as_mut_ptr()) != 0 {
                return;
            }
        }
        sensors(&log, card);
    }
}

fn listed(about: &[u8]) -> Vec<(u32, c_int)> {
    let number = |bytes: &[u8], at: usize| {
        bytes[at..]
            .first_chunk()
            .map_or(0, |found| u32::from_le_bytes(*found))
    };
    about
        .as_chunks::<ADAPTER_BYTES>()
        .0
        .iter()
        .map(|adapter| (number(adapter, BUS_AT), number(adapter, 4) as c_int))
        .collect()
}

fn sensors(log: &[c_int], card: &mut Card) {
    let of = |sensor: usize| {
        (log[1 + sensor * 2] != 0)
            .then(|| log[2 + sensor * 2])
            .and_then(|value| u32::try_from(value).ok())
    };
    card.mhz = of(1).or(card.mhz);
    card.memory_mhz = of(2).or(card.memory_mhz);
    card.temp = of(8).or(of(28)).or(card.temp);
    card.rpm = of(14).or(card.rpm);
    card.fan = of(15);
    card.load = of(19).or(card.load);
    card.watts = of(23);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sensors_a_card_says_it_has_are_read() {
        let mut log = [0; 1 + SENSORS * 2];
        for (sensor, value) in [(8, 61), (15, 40), (23, 190)] {
            log[1 + sensor * 2] = 1;
            log[2 + sensor * 2] = value;
        }
        log[2 + 19 * 2] = 77;
        let mut card = Card {
            load: Some(3),
            ..Default::default()
        };
        sensors(&log, &mut card);
        assert_eq!(
            (card.temp, card.fan, card.watts, card.load),
            (Some(61), Some(40), Some(190), Some(3))
        );
    }
}
