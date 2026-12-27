use std::path::Path;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGR, IWICBitmapFrameDecode, IWICBitmapSource, IWICImagingFactory,
    WICBitmapCacheOnLoad, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal,
    WICBitmapTransformFlipVertical, WICBitmapTransformRotate0, WICBitmapTransformRotate90,
    WICBitmapTransformRotate180, WICBitmapTransformRotate270, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt16;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, HSTRING, Interface, Result, w};

#[derive(Clone, Copy)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub fill: bool,
}

impl Frame {
    pub fn size(self, width: u32, height: u32) -> (u32, u32) {
        let across = f64::from(self.width.clamp(16, 4096)) / f64::from(width.max(1));
        let down = f64::from(self.height.clamp(16, 4096)) / f64::from(height.max(1));
        let scale = if self.fill {
            across.max(down)
        } else {
            across.min(down)
        }
        .min(1.);
        let shrink = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        (shrink(width), shrink(height))
    }
}

fn factory() -> Result<IWICImagingFactory> {
    crate::collect::audio::prepare();
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL) }
}

pub fn from_file(path: &Path, frame: Frame) -> Result<Vec<u8>> {
    let factory = factory()?;
    unsafe {
        let page = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?
            .GetFrame(0)?;
        jpeg(&factory, &page.cast()?, orientation(&page), frame)
    }
}

pub fn from_bytes(bytes: &[u8], frame: Frame) -> Result<Vec<u8>> {
    let factory = factory()?;
    unsafe {
        let input = SHCreateMemStream(Some(bytes)).ok_or_else(Error::from_thread)?;
        let page = factory
            .CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        jpeg(&factory, &page.cast()?, orientation(&page), frame)
    }
}

pub fn from_pixels(bytes: &[u8], width: u32, height: u32, frame: Frame) -> Result<Vec<u8>> {
    let factory = factory()?;
    unsafe {
        let whole = factory.CreateBitmapFromMemory(
            width,
            height,
            &GUID_WICPixelFormat32bppBGR,
            width * 4,
            bytes,
        )?;
        jpeg(&factory, &whole.cast()?, 1, frame)
    }
}

unsafe fn orientation(page: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let Ok(reader) = page.GetMetadataQueryReader() else {
            return 1;
        };
        let mut found = Default::default();
        match reader.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut found) {
            Ok(()) => PropVariantToUInt16(&found).unwrap_or(1),
            Err(_) => 1,
        }
    }
}

unsafe fn jpeg(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    orientation: u16,
    frame: Frame,
) -> Result<Vec<u8>> {
    let sideways = orientation >= 5;
    let turn = match orientation {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 | 6 => WICBitmapTransformRotate90,
        7 | 8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    };
    unsafe {
        let (mut width, mut height) = (0, 0);
        source.GetSize(&mut width, &mut height)?;
        let (width, height) = if sideways {
            let (height, width) = frame.size(height, width);
            (width, height)
        } else {
            frame.size(width, height)
        };
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(source, width, height, WICBitmapInterpolationModeFant)?;
        let mut picture: IWICBitmapSource = factory
            .CreateBitmapFromSource(&scaler, WICBitmapCacheOnLoad)?
            .cast()?;
        if turn != WICBitmapTransformRotate0 {
            let turned = factory.CreateBitmapFlipRotator()?;
            turned.Initialize(&picture, turn)?;
            picture = turned.cast()?;
        }
        let plain = factory.CreateFormatConverter()?;
        plain.Initialize(
            &picture,
            &GUID_WICPixelFormat24bppBGR,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )?;
        let stream: IStream = SHCreateMemStream(None).ok_or_else(Error::from_thread)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut page = None;
        encoder.CreateNewFrame(&mut page, std::ptr::null_mut())?;
        let page = page.ok_or_else(Error::from_thread)?;
        page.Initialize(None)?;
        page.WriteSource(&plain, std::ptr::null())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_fitted_or_filled_and_never_enlarged() {
        let frame = |fill| Frame {
            width: 400,
            height: 400,
            fill,
        };
        assert_eq!(frame(false).size(4000, 2000), (400, 200));
        assert_eq!(frame(true).size(4000, 2000), (800, 400));
        assert_eq!(frame(true).size(100, 50), (100, 50));
    }

    #[test]
    fn pixels_become_a_jpeg_that_fits() {
        let frame = Frame {
            width: 20,
            height: 100,
            fill: false,
        };
        let jpeg = from_pixels(&[90; 40 * 30 * 4], 40, 30, frame).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
        let start = jpeg.windows(2).position(|two| two == [0xff, 0xc0]).unwrap();
        assert_eq!(jpeg[start + 5..start + 9], [0, 15, 0, 20]);
    }

    #[test]
    fn a_picture_comes_out_as_a_smaller_jpeg() {
        let mut bmp = b"BM".to_vec();
        bmp.extend((54 + 64 * 64 * 4u32).to_le_bytes());
        bmp.extend([0; 4]);
        bmp.extend(54u32.to_le_bytes());
        bmp.extend(40u32.to_le_bytes());
        bmp.extend(64i32.to_le_bytes());
        bmp.extend(64i32.to_le_bytes());
        bmp.extend(1u16.to_le_bytes());
        bmp.extend(32u16.to_le_bytes());
        bmp.extend([0; 24]);
        bmp.extend([90; 64 * 64 * 4]);
        let frame = Frame {
            width: 32,
            height: 32,
            fill: false,
        };
        let jpeg = from_bytes(&bmp, frame).unwrap();
        assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]));
    }
}
