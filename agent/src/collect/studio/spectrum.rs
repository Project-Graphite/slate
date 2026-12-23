use crate::collect::audio;
use crate::hub::Hub;
use serde_json::json;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IMMDevice, WAVEFORMATEX, eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::Result;

const BANDS: usize = 48;
const SAMPLES: usize = 2048;
const RATE: u32 = 48_000;
const FLOAT: u16 = 3;
const LOWEST: f64 = 40.;
const HIGHEST: f64 = 16_000.;
const FLOOR: f64 = -66.;
const TOP: f64 = -6.;
const SLOPE: f64 = 3.;
const FRAME: Duration = Duration::from_millis(40);
const SILENCE: Duration = Duration::from_millis(250);

pub fn format(rate: u32, channels: u16) -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * u32::from(channels) * 4,
        nBlockAlign: channels * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

struct Loopback {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    device: String,
}

fn source(current: &str) -> Result<IMMDevice> {
    let (mut loudest, mut most, mut own) = (audio::default_device(eRender)?, 0., None);
    for device in audio::endpoints(eRender)? {
        let meter: IAudioMeterInformation = unsafe { device.Activate(CLSCTX_ALL, None)? };
        let peak = unsafe { meter.GetPeakValue()? };
        if audio::take(unsafe { device.GetId()? }) == current {
            own = Some((device.clone(), peak));
        }
        if peak > most {
            (loudest, most) = (device, peak);
        }
    }
    Ok(match own {
        Some((device, peak)) if peak > 0. && peak * 2. >= most => device,
        _ => loudest,
    })
}

impl Loopback {
    fn open() -> Result<Self> {
        unsafe {
            let device = source("")?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000,
                0,
                &format(RATE, 2),
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                capture,
                device: audio::take(device.GetId()?),
            })
        }
    }

    fn drain(&self, ring: &mut Vec<f32>) -> Result<bool> {
        let mut heard = false;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let mut data = std::ptr::null_mut();
                let mut frames = 0;
                let mut flags = 0;
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    let samples =
                        std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * 2);
                    ring.extend(
                        samples
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|pair| (pair[0] + pair[1]) / 2.),
                    );
                    heard = true;
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        let extra = ring.len().saturating_sub(SAMPLES);
        ring.drain(..extra);
        Ok(heard)
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

fn listen(hub: &Hub) -> Result<()> {
    let loopback = Loopback::open()?;
    let mut ring = Vec::new();
    let mut heard = Instant::now();
    let mut checked = Instant::now();
    while hub.watched("spectrum") {
        if loopback.drain(&mut ring)? {
            heard = Instant::now();
        }
        let shown = if heard.elapsed() > SILENCE || ring.len() < SAMPLES {
            [0; BANDS]
        } else {
            bands(&ring, f64::from(RATE))
        };
        hub.publish("spectrum", &json!({"b": shown.as_slice()}));
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            if audio::take(unsafe { source(&loopback.device)?.GetId()? }) != loopback.device {
                break;
            }
        }
        std::thread::sleep(FRAME);
    }
    Ok(())
}

pub fn run(hub: &Hub) -> ! {
    audio::prepare();
    loop {
        hub.wait_watched("spectrum");
        if let Err(error) = listen(hub) {
            crate::log::write(&format!("spectrum: {}", error.message()));
            hub.rest("spectrum", Duration::from_secs(3));
        }
    }
}

fn bands(samples: &[f32], rate: f64) -> [u8; BANDS] {
    let last = (SAMPLES - 1) as f64;
    let mut real = samples[..SAMPLES]
        .iter()
        .enumerate()
        .map(|(at, sample)| {
            let window = 0.5 * (1. - (std::f64::consts::TAU * at as f64 / last).cos());
            if sample.is_finite() {
                f64::from(*sample) * window
            } else {
                0.
            }
        })
        .collect::<Vec<_>>();
    let mut imaginary = vec![0.; SAMPLES];
    transform(&mut real, &mut imaginary);
    let bin = rate / SAMPLES as f64;
    let top = HIGHEST.min(rate / 2. * 0.95);
    std::array::from_fn(|band| {
        let edge = |at: usize| LOWEST * (top / LOWEST).powf(at as f64 / BANDS as f64);
        let (low, high) = (edge(band), edge(band + 1));
        let first = ((low / bin) as usize).max(1);
        let after = ((high / bin).ceil() as usize).clamp(first + 1, SAMPLES / 2);
        let peak = (first..after)
            .map(|at| real[at].hypot(imaginary[at]))
            .fold(0., f64::max);
        let level = 20. * (peak * 4. / SAMPLES as f64 + 1e-9).log10()
            + SLOPE * ((low * high).sqrt() / 1_000.).log2();
        (((level - FLOOR) / (TOP - FLOOR)).clamp(0., 1.) * 100.).round() as u8
    })
}

fn transform(real: &mut [f64], imaginary: &mut [f64]) {
    let size = real.len();
    let mut swapped = 0;
    for at in 1..size {
        let mut bit = size >> 1;
        while swapped & bit != 0 {
            swapped ^= bit;
            bit >>= 1;
        }
        swapped ^= bit;
        if at < swapped {
            real.swap(at, swapped);
            imaginary.swap(at, swapped);
        }
    }
    let mut length = 2;
    while length <= size {
        let (turn_sin, turn_cos) = (-std::f64::consts::TAU / length as f64).sin_cos();
        for start in (0..size).step_by(length) {
            let (mut cos, mut sin) = (1., 0.);
            for offset in 0..length / 2 {
                let (one, other) = (start + offset, start + offset + length / 2);
                let turned = real[other] * cos - imaginary[other] * sin;
                let lifted = real[other] * sin + imaginary[other] * cos;
                real[other] = real[one] - turned;
                imaginary[other] = imaginary[one] - lifted;
                real[one] += turned;
                imaginary[one] += lifted;
                (cos, sin) = (
                    cos * turn_cos - sin * turn_sin,
                    cos * turn_sin + sin * turn_cos,
                );
            }
        }
        length <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_bar_and_silence_lights_none() {
        let tone = |frequency: f64| {
            let samples = (0..SAMPLES)
                .map(|at| {
                    (std::f64::consts::TAU * frequency * at as f64 / f64::from(RATE)).sin() as f32
                        * 0.5
                })
                .collect::<Vec<_>>();
            let shown = bands(&samples, f64::from(RATE));
            (0..BANDS).max_by_key(|at| shown[*at]).unwrap()
        };
        let (low, high) = (tone(100.), tone(8_000.));
        assert!(low < 12 && high > 34, "{low} {high}");
        assert_eq!(bands(&[0.; SAMPLES], f64::from(RATE)), [0; BANDS]);
    }
}
