use super::display::{Carried, Shown, Size};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_COLOR_SPACE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11CreateDevice, ID3D11Device, ID3D11Multithread,
    ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice, ID3D11VideoProcessor,
    ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonBufferSize, CODECAPI_AVEncCommonMeanBitRate,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode,
    ICodecAPI, IMFActivate, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEventGenerator,
    IMFShutdown, IMFTransform, METransformHaveOutput, METransformNeedInput, MF_E_NOTACCEPTING,
    MF_E_TRANSFORM_STREAM_CHANGE, MF_EVENT_FLAG_NONE, MF_LOW_LATENCY, MF_MT_AVG_BITRATE,
    MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
    MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX,
    MF_TRANSFORM_ASYNC_UNLOCK, MF_VERSION, MFCreateAttributes, MFCreateDXGIDeviceManager,
    MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateSample, MFMediaType_Video,
    MFNominalRange_16_235, MFSTARTUP_LITE, MFSampleExtension_CleanPoint, MFStartup,
    MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_ADAPTER_LUID, MFT_ENUM_FLAG_HARDWARE,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER,
    MFT_REGISTER_TYPE_INFO, MFTEnum2, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive, MFVideoPrimaries_BT709, MFVideoTransFunc_709,
    MFVideoTransferMatrix_BT709, eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_High,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{
    GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
    ProcessPowerThrottling, SetProcessInformation,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{BOOL, Interface, factory};

const HERTZ: u32 = 60;
const BITS_PER_PIXEL: f64 = 0.17;
const FULL_RANGE: D3D11_VIDEO_PROCESSOR_COLOR_SPACE = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
    _bitfield: 0b10_0000,
};
const TV_RANGE_BT709: D3D11_VIDEO_PROCESSOR_COLOR_SPACE = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
    _bitfield: 0b01_0100,
};
const TEXTURES: usize = 6;
const HUNDRED_NANOSECONDS: u128 = 100;

#[derive(Debug, PartialEq)]
pub enum Event {
    Drawn,
    Wants,
    Ready,
    Failed,
    Seen(u64),
    Key,
    Visible(bool),
    Mouse(bool),
    Left,
}

struct Canvas {
    texture: ID3D11Texture2D,
    view: ID3D11VideoProcessorOutputView,
}

struct Converter {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    processors: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    canvases: Vec<Canvas>,
    latest: usize,
}

impl Converter {
    fn new(device: &ID3D11Device, size: Size) -> windows::core::Result<Self> {
        let rate = DXGI_RATIONAL {
            Numerator: HERTZ,
            Denominator: 1,
        };
        unsafe {
            let video: ID3D11VideoDevice = device.cast()?;
            let context: ID3D11VideoContext = device.GetImmediateContext()?.cast()?;
            let processors =
                video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: rate,
                    InputWidth: size.width,
                    InputHeight: size.height,
                    OutputFrameRate: rate,
                    OutputWidth: size.width,
                    OutputHeight: size.height,
                    Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
                })?;
            let processor = video.CreateVideoProcessor(&processors, 0)?;
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            context.VideoProcessorSetStreamColorSpace(&processor, 0, &FULL_RANGE);
            context.VideoProcessorSetOutputColorSpace(&processor, &TV_RANGE_BT709);
            let canvases = (0..TEXTURES)
                .map(|_| {
                    let mut texture = None;
                    device.CreateTexture2D(
                        &D3D11_TEXTURE2D_DESC {
                            Width: size.width,
                            Height: size.height,
                            MipLevels: 1,
                            ArraySize: 1,
                            Format: DXGI_FORMAT_NV12,
                            SampleDesc: DXGI_SAMPLE_DESC {
                                Count: 1,
                                Quality: 0,
                            },
                            Usage: D3D11_USAGE_DEFAULT,
                            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                            ..Default::default()
                        },
                        None,
                        Some(&mut texture),
                    )?;
                    let texture = texture.expect("Windows made the texture");
                    let mut view = None;
                    video.CreateVideoProcessorOutputView(
                        &texture,
                        &processors,
                        &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                            ..Default::default()
                        },
                        Some(&mut view),
                    )?;
                    Ok(Canvas {
                        texture,
                        view: view.expect("Windows made the view"),
                    })
                })
                .collect::<windows::core::Result<Vec<_>>>()?;
            Ok(Self {
                device: video,
                context,
                processors,
                processor,
                canvases,
                latest: 0,
            })
        }
    }

    fn convert(&mut self, picture: &ID3D11Texture2D) -> windows::core::Result<()> {
        let next = (self.latest + 1) % self.canvases.len();
        unsafe {
            let mut view = None;
            self.device.CreateVideoProcessorInputView(
                picture,
                &self.processors,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut view),
            )?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: std::mem::ManuallyDrop::new(view),
                ..Default::default()
            };
            let done = self.context.VideoProcessorBlt(
                &self.processor,
                &self.canvases[next].view,
                0,
                std::slice::from_ref(&stream),
            );
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            done?;
        }
        self.latest = next;
        Ok(())
    }

    fn latest(&self) -> &ID3D11Texture2D {
        &self.canvases[self.latest].texture
    }
}

struct ExactTimers;

impl ExactTimers {
    fn start() -> Self {
        let honoured = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        unsafe {
            let _ = SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const honoured).cast(),
                size_of_val(&honoured) as u32,
            );
            timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for ExactTimers {
    fn drop(&mut self) {
        unsafe { timeEndPeriod(1) };
    }
}

struct Encoder {
    transform: IMFTransform,
    codec: ICodecAPI,
    started: Instant,
    _manager: IMFDXGIDeviceManager,
}

fn pair(first: u32, second: u32) -> u64 {
    u64::from(first) << 32 | u64::from(second)
}

fn encoders(adapter: LUID) -> windows::core::Result<Vec<IMFActivate>> {
    let kind = |subtype| MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    };
    unsafe {
        let mut only = None;
        MFCreateAttributes(&mut only, 1)?;
        let only: IMFAttributes = only.expect("Windows made the attributes");
        only.SetBlob(
            &MFT_ENUM_ADAPTER_LUID,
            std::slice::from_raw_parts((&raw const adapter).cast(), size_of::<LUID>()),
        )?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&kind(MFVideoFormat_NV12)),
            Some(&kind(MFVideoFormat_H264)),
            &only,
            &mut list,
            &mut count,
        )?;
        let found = (0..count as usize)
            .filter_map(|index| list.add(index).read())
            .collect();
        CoTaskMemFree(Some(list.cast()));
        Ok(found)
    }
}

impl Encoder {
    fn new(
        activate: &IMFActivate,
        device: &ID3D11Device,
        size: Size,
    ) -> windows::core::Result<Self> {
        let bits = (f64::from(size.width * size.height * HERTZ) * BITS_PER_PIXEL) as u32;
        unsafe {
            let transform: IMFTransform = activate.ActivateObject()?;
            let attributes = transform.GetAttributes()?;
            attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            attributes.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.expect("Windows made the device manager");
            manager.ResetDevice(device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            let codec: ICodecAPI = transform.cast()?;
            for (setting, value) in [
                (
                    CODECAPI_AVEncCommonRateControlMode,
                    VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
                ),
                (CODECAPI_AVEncCommonMeanBitRate, VARIANT::from(bits)),
                (CODECAPI_AVEncCommonBufferSize, VARIANT::from(bits / 80)),
                (CODECAPI_AVEncMPVGOPSize, VARIANT::from(HERTZ * 600)),
                (CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32)),
                (CODECAPI_AVLowLatencyMode, VARIANT::from(true)),
            ] {
                if codec.IsSupported(&setting).is_ok() {
                    codec.SetValue(&setting, &value)?;
                }
            }
            for (subtype, output) in [(MFVideoFormat_H264, true), (MFVideoFormat_NV12, false)] {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.width, size.height))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, pair(HERTZ, 1))?;
                kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                if output {
                    kind.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
                    kind.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
                    transform.SetOutputType(0, &kind, 0)?;
                } else {
                    transform.SetInputType(0, &kind, 0)?;
                }
            }
            Ok(Self {
                transform,
                codec,
                started: Instant::now(),
                _manager: manager,
            })
        }
    }

    fn start(&self, events: Sender<Event>) -> windows::core::Result<()> {
        unsafe {
            let source: Carried<IMFMediaEventGenerator> = Carried(self.transform.cast()?);
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            self.transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            thread::spawn(move || {
                let source = source.open();
                while let Ok(kind) = source
                    .GetEvent(MF_EVENT_FLAG_NONE)
                    .and_then(|event| event.GetType())
                {
                    let event = match kind as i32 {
                        kind if kind == METransformNeedInput.0 => Event::Wants,
                        kind if kind == METransformHaveOutput.0 => Event::Ready,
                        _ => continue,
                    };
                    if events.send(event).is_err() {
                        return;
                    }
                }
                let _ = events.send(Event::Failed);
            });
        }
        Ok(())
    }

    fn feed(&self, picture: &ID3D11Texture2D, key: bool) -> windows::core::Result<bool> {
        unsafe {
            if key {
                self.codec
                    .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))?;
            }
            let sample = MFCreateSample()?;
            sample.AddBuffer(&MFCreateDXGISurfaceBuffer(
                &ID3D11Texture2D::IID,
                picture,
                0,
                false,
            )?)?;
            sample
                .SetSampleTime((self.started.elapsed().as_nanos() / HUNDRED_NANOSECONDS) as i64)?;
            sample.SetSampleDuration(i64::from(10_000_000 / HERTZ))?;
            match self.transform.ProcessInput(0, &sample, 0) {
                Ok(()) => Ok(true),
                Err(error) if error.code() == MF_E_NOTACCEPTING => Ok(false),
                Err(error) => Err(error),
            }
        }
    }

    fn take(&self) -> windows::core::Result<Option<Vec<u8>>> {
        let mut output = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut status = 0;
        unsafe {
            let done = self.transform.ProcessOutput(0, &mut output, &mut status);
            let [mut output] = output;
            let sample = std::mem::ManuallyDrop::take(&mut output.pSample);
            std::mem::ManuallyDrop::drop(&mut output.pEvents);
            if let Err(error) = done {
                if error.code() != MF_E_TRANSFORM_STREAM_CHANGE {
                    return Err(error);
                }
                let kind = self.transform.GetOutputAvailableType(0, 0)?;
                self.transform.SetOutputType(0, &kind, 0)?;
                return Ok(None);
            }
            let Some(sample) = sample else {
                return Ok(None);
            };
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let mut packet = std::slice::from_raw_parts(data, length as usize).to_vec();
            buffer.Unlock()?;
            if sample.GetUINT32(&MFSampleExtension_CleanPoint) == Ok(1) && !has_setup(&packet) {
                let mut whole = self.setup()?;
                whole.append(&mut packet);
                packet = whole;
            }
            Ok(Some(packet))
        }
    }

    fn setup(&self) -> windows::core::Result<Vec<u8>> {
        unsafe {
            let kind = self.transform.GetOutputCurrentType(0)?;
            let mut bytes = vec![0; kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)? as usize];
            kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut bytes, None)?;
            Ok(bytes)
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            if let Ok(end) = self.transform.cast::<IMFShutdown>() {
                let _ = end.Shutdown();
            }
        }
    }
}

pub fn has_setup(packet: &[u8]) -> bool {
    packet
        .windows(4)
        .take(256)
        .any(|bytes| bytes[..3] == [0, 0, 1] && bytes[3] & 0x1f == 7)
}

fn adapters(name: &str) -> windows::core::Result<Vec<IDXGIAdapter1>> {
    let mut adapters = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        (0..)
            .map_while(|index| factory.EnumAdapters1(index).ok())
            .collect::<Vec<_>>()
    };
    adapters.sort_by_key(|adapter| {
        !(0..)
            .map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok())
            .filter_map(|output| unsafe { output.GetDesc() }.ok())
            .any(|output| {
                String::from_utf16_lossy(&output.DeviceName).trim_end_matches('\0') == name
            })
    });
    Ok(adapters)
}

pub fn device_on(adapter: Option<&IDXGIAdapter1>) -> windows::core::Result<ID3D11Device> {
    let (kind, flags) = match adapter {
        Some(_) => (
            D3D_DRIVER_TYPE_UNKNOWN,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        ),
        None => (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
    };
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            adapter.map(|adapter| &**adapter),
            kind,
            HMODULE::default(),
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    let device: ID3D11Device = device.expect("Windows made the graphics device");
    let _: BOOL = unsafe {
        device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true)
    };
    Ok(device)
}

pub fn winrt_of(device: &ID3D11Device) -> windows::core::Result<IDirect3DDevice> {
    unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast() }
}

pub fn surface_of(frame: &Direct3D11CaptureFrame) -> windows::core::Result<ID3D11Texture2D> {
    unsafe {
        frame
            .Surface()?
            .cast::<IDirect3DDxgiInterfaceAccess>()?
            .GetInterface()
    }
}

pub struct Film {
    size: Size,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    converter: Converter,
    encoder: Encoder,
    _timers: ExactTimers,
}

impl Film {
    pub fn start(shown: &Shown, events: &Sender<Event>) -> Result<Self, String> {
        let failed = |error: windows::core::Error| error.message();
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map_err(failed)?;
        let mut last = "This PC has no graphics card that can send video".to_owned();
        for adapter in adapters(&shown.name).map_err(failed)? {
            let found = unsafe { adapter.GetDesc1() }
                .and_then(|about| encoders(about.AdapterLuid))
                .map_err(failed)?;
            for encoder in found {
                match Self::on(&adapter, &encoder, shown, events) {
                    Ok(film) => return Ok(film),
                    Err(error) => last = error.message(),
                }
            }
        }
        Err(last)
    }

    fn on(
        adapter: &IDXGIAdapter1,
        encoder: &IMFActivate,
        shown: &Shown,
        events: &Sender<Event>,
    ) -> windows::core::Result<Self> {
        let device = device_on(Some(adapter))?;
        let timers = ExactTimers::start();
        let encoder = Encoder::new(encoder, &device, shown.size)?;
        let converter = Converter::new(&device, shown.size)?;
        let item: GraphicsCaptureItem = unsafe {
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                .CreateForMonitor(shown.monitor)?
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_of(&device)?,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 {
                Width: shown.size.width as i32,
                Height: shown.size.height as i32,
            },
        )?;
        let drawn = events.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = drawn.send(Event::Drawn);
            Ok(())
        }))?;
        let closed = events.clone();
        item.Closed(&TypedEventHandler::new(move |_, _| {
            let _ = closed.send(Event::Failed);
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 10_000 });
        encoder.start(events.clone())?;
        session.StartCapture()?;
        Ok(Self {
            size: shown.size,
            pool,
            session,
            converter,
            encoder,
            _timers: timers,
        })
    }

    pub fn draw(&mut self) -> Result<bool, String> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let failed = |error: windows::core::Error| error.message();
        let size = frame.ContentSize().map_err(failed)?;
        if (size.Width as u32, size.Height as u32) != (self.size.width, self.size.height) {
            return Err("the size changed".to_owned());
        }
        surface_of(&frame)
            .and_then(|texture| self.converter.convert(&texture))
            .map_err(failed)?;
        Ok(true)
    }

    pub fn feed(&self, key: bool) -> Result<bool, String> {
        self.encoder
            .feed(self.converter.latest(), key)
            .map_err(|error| error.message())
    }

    pub fn take(&self) -> Result<Option<Vec<u8>>, String> {
        self.encoder.take().map_err(|error| error.message())
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_frame_is_whole_only_with_its_setup() {
        assert!(has_setup(&[0, 0, 0, 1, 0x67, 1, 2, 3]));
        assert!(has_setup(&[0, 0, 0, 1, 0x09, 0x10, 0, 0, 0, 1, 0x67, 1]));
        assert!(!has_setup(&[0, 0, 0, 1, 0x65, 1, 2, 3]));
        assert!(!has_setup(&[]));
    }
}
