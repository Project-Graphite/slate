use crate::collect::extrascreen::picture::{device_on, surface_of, winrt_of};
use std::sync::{Arc, Mutex};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Result, factory};

const BUFFERS: i32 = 3;
const PIXEL: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

pub struct Eye {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

impl Eye {
    pub fn open() -> Result<Self> {
        let device = device_on(None)?;
        Ok(Self {
            context: unsafe { device.GetImmediateContext()? },
            winrt: winrt_of(&device)?,
            device,
        })
    }

    pub fn film(&self, window: HWND) -> Result<Film> {
        let item: GraphicsCaptureItem = unsafe {
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                .CreateForWindow(window)?
        };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &self.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            BUFFERS,
            size,
        )?;
        let newest = Arc::new(Mutex::new(None));
        let shelf = newest.clone();
        pool.FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, _>::new(
            move |pool, _| {
                if let Some(frame) = pool.as_ref().and_then(|pool| pool.TryGetNextFrame().ok()) {
                    *shelf.lock().unwrap() = Some(frame);
                }
                Ok(())
            },
        ))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsBorderRequired(false);
        session.SetIsCursorCaptureEnabled(false)?;
        session.StartCapture()?;
        Ok(Film {
            size,
            pool,
            session,
            newest,
        })
    }

    pub fn read(
        &self,
        frame: &Direct3D11CaptureFrame,
        cut: impl FnOnce(u32, u32) -> Area,
    ) -> Result<Pixels> {
        let size = frame.ContentSize()?;
        let area = cut(size.Width.max(1) as u32, size.Height.max(1) as u32);
        let picture = surface_of(frame)?;
        let mut copy = None;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let row = area.width as usize * PIXEL;
        let mut bytes = Vec::with_capacity(row * area.height as usize);
        unsafe {
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: area.width,
                    Height: area.height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut copy),
            )?;
            let copy: ID3D11Texture2D = copy.expect("Windows made the texture");
            self.context.CopySubresourceRegion(
                &copy,
                0,
                0,
                0,
                0,
                &picture,
                0,
                Some(&D3D11_BOX {
                    left: area.left,
                    top: area.top,
                    front: 0,
                    right: area.left + area.width,
                    bottom: area.top + area.height,
                    back: 1,
                }),
            );
            self.context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for line in 0..area.height as usize {
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    mapped
                        .pData
                        .cast::<u8>()
                        .add(line * mapped.RowPitch as usize),
                    row,
                ));
            }
            self.context.Unmap(&copy, 0);
        }
        Ok(Pixels {
            width: area.width,
            height: area.height,
            bytes,
        })
    }
}

pub struct Film {
    size: SizeInt32,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    newest: Arc<Mutex<Option<Direct3D11CaptureFrame>>>,
}

impl Film {
    pub fn take(&self) -> Option<Direct3D11CaptureFrame> {
        self.newest.lock().unwrap().take()
    }

    pub fn fits(&self, frame: &Direct3D11CaptureFrame) -> bool {
        frame.ContentSize().is_ok_and(|size| size == self.size)
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let (session, pool) = (self.session.clone(), self.pool.clone());
        std::thread::spawn(move || {
            let _ = session.Close();
            let _ = pool.Close();
        });
    }
}
