use super::{address, fetch};
use crate::apps::base64;
use crate::registry::Registry;
use serde_json::{Value, json};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, IWICImagingFactory, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::SHCreateMemStream;

const FILE: u64 = 12 * 1024 * 1024;
const WIDEST: u32 = 1920;

fn fitted(width: u32, height: u32, most: u32) -> (u32, u32) {
    let longest = width.max(height).max(1);
    let shrink = |side: u32| {
        (u64::from(side) * u64::from(most.min(longest)) / u64::from(longest)).max(1) as u32
    };
    (shrink(width), shrink(height))
}

fn encode(file: &[u8], most: u32) -> windows::core::Result<Vec<u8>> {
    crate::collect::audio::prepare();
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let input = SHCreateMemStream(Some(file)).ok_or_else(windows::core::Error::from_thread)?;
        let frame = factory
            .CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let (width, height) = fitted(width, height, most);
        let scaled = factory.CreateBitmapScaler()?;
        scaled.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let stream: IStream =
            SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut page = None;
        encoder.CreateNewFrame(&mut page, std::ptr::null_mut())?;
        let page = page.ok_or_else(windows::core::Error::from_thread)?;
        page.Initialize(None)?;
        page.WriteSource(&scaled, std::ptr::null())?;
        page.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

pub fn fetched(url: &str, home: &str, width: u32) -> Result<Value, String> {
    let file = fetch::get(url, &[], FILE, fetch::Reach::Near(home))?;
    let jpeg =
        encode(&file.bytes, width).map_err(|_| "That address did not give a picture".to_owned())?;
    Ok(json!({"jpeg": base64(&jpeg)}))
}

pub fn register(registry: &mut Registry) {
    registry.family("picture", &[], |message| {
        match message["act"].as_str().unwrap_or_default() {
            "picture.get" => {
                let url = message["url"].as_str().unwrap_or_default().trim();
                let url = if url.contains("://") {
                    url.to_owned()
                } else {
                    format!("http://{url}")
                };
                let home = address::split(&url)
                    .ok_or("That is not a web address")?
                    .host;
                let width = message["width"]
                    .as_u64()
                    .unwrap_or(1_280)
                    .clamp(64, u64::from(WIDEST));
                fetched(&url, home, width as u32)
            }
            other => Err(format!("unknown action {other}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_shrunk_and_never_grown() {
        assert_eq!(fitted(4_000, 2_000, 1_000), (1_000, 500));
        assert_eq!(fitted(100, 50, 1_000), (100, 50));
        assert_eq!(fitted(5_000, 1, 1_000), (1_000, 1));
        let mut bitmap = b"BM".to_vec();
        for part in [58_u32, 0, 54, 40, 1, 1] {
            bitmap.extend(part.to_le_bytes());
        }
        bitmap.extend([1, 0, 24, 0]);
        bitmap.extend([0; 24]);
        bitmap.extend([0, 0, 255, 0]);
        assert_eq!(encode(&bitmap, 100).unwrap()[..2], [0xff, 0xd8]);
        assert!(encode(b"not a picture", 100).is_err());
    }
}
