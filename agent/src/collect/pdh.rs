use std::time::{Duration, Instant};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::core::{HSTRING, PCWSTR};

pub const FIRST_SAMPLE: Duration = Duration::from_millis(250);
pub const STALE: Duration = Duration::from_secs(10);

pub struct Query {
    handle: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
    collected: Instant,
}

impl Query {
    pub fn open(paths: &[&str]) -> Option<Self> {
        let mut query = Self {
            handle: PDH_HQUERY::default(),
            counters: Vec::new(),
            collected: Instant::now(),
        };
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query.handle) != 0 {
                return None;
            }
            for path in paths {
                let mut counter = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(query.handle, &HSTRING::from(*path), 0, &mut counter) != 0
                {
                    return None;
                }
                query.counters.push(counter);
            }
            PdhCollectQueryData(query.handle);
        }
        std::thread::sleep(FIRST_SAMPLE);
        Some(query)
    }

    pub fn collect(&mut self) -> bool {
        if self.collected.elapsed() > STALE {
            unsafe { PdhCollectQueryData(self.handle) };
            std::thread::sleep(FIRST_SAMPLE);
        }
        self.collected = Instant::now();
        unsafe { PdhCollectQueryData(self.handle) == 0 }
    }

    pub fn values(&self, counter: usize) -> Vec<(String, f64)> {
        let (mut size, mut count) = (0, 0);
        unsafe {
            let counter = self.counters[counter];
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
                != PDH_MORE_DATA
            {
                return Vec::new();
            }
            let mut buffer = vec![0u64; size as usize / 8 + 1];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items),
            ) != 0
            {
                return Vec::new();
            }
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|item| item.FmtValue.CStatus <= 1)
                .map(|item| {
                    (
                        item.szName.to_string().unwrap_or_default(),
                        item.FmtValue.Anonymous.doubleValue,
                    )
                })
                .collect()
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.handle);
        }
    }
}
