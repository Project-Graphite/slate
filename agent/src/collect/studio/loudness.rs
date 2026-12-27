use super::player::Source;
use std::f64::consts::PI;
use std::time::Duration;
use windows::core::Result;

const WANTED: f64 = -18.;
const MOST: f64 = 12.;
const ENOUGH: Duration = Duration::from_secs(120);
const SILENCE: f64 = -70.;
const BLOCK: usize = 4;

#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    held: [f64; 2],
}

impl Filter {
    fn shelf(rate: f64) -> Self {
        let (at, high) = (
            (PI * 1_681.974_450_955_533 / rate).tan(),
            1.584_864_701_130_855,
        );
        let (slope, band) = (at / 0.707_175_236_955_419_6, 1.258_720_930_232_562);
        let over = 1. + slope + at * at;
        Self {
            b: [
                (high + band * slope + at * at) / over,
                2. * (at * at - high) / over,
                (high - band * slope + at * at) / over,
            ],
            a: [2. * (at * at - 1.) / over, (1. - slope + at * at) / over],
            held: [0.; 2],
        }
    }

    fn rumble(rate: f64) -> Self {
        let at = (PI * 38.135_470_876_024_44 / rate).tan();
        let slope = at / 0.500_327_037_323_877_3;
        let over = 1. + slope + at * at;
        Self {
            b: [1., -2., 1.],
            a: [2. * (at * at - 1.) / over, (1. - slope + at * at) / over],
            held: [0.; 2],
        }
    }

    fn pass(&mut self, sample: f64) -> f64 {
        let out = self.b[0] * sample + self.held[0];
        self.held[0] = self.b[1] * sample - self.a[0] * out + self.held[1];
        self.held[1] = self.b[2] * sample - self.a[1] * out;
        out
    }
}

struct Meter {
    filters: Vec<[Filter; 2]>,
    step: usize,
    frames: usize,
    sum: f64,
    steps: Vec<f64>,
    peak: f64,
}

impl Meter {
    fn new(rate: u32, channels: u16) -> Self {
        let rate = f64::from(rate);
        Self {
            filters: vec![[Filter::shelf(rate), Filter::rumble(rate)]; channels.into()],
            step: (rate / 10.) as usize,
            frames: 0,
            sum: 0.,
            steps: Vec::new(),
            peak: 0.,
        }
    }

    fn hear(&mut self, samples: &[f32]) {
        let both = if self.filters.len() == 1 { 2. } else { 1. };
        for frame in samples.chunks_exact(self.filters.len()) {
            for (sample, [shelf, rumble]) in frame.iter().zip(&mut self.filters) {
                let sample = f64::from(*sample);
                self.peak = self.peak.max(sample.abs());
                self.sum += rumble.pass(shelf.pass(sample)).powi(2) * both;
            }
            self.frames += 1;
            if self.frames == self.step {
                self.end_step();
            }
        }
    }

    fn end_step(&mut self) {
        self.steps.push(self.sum / self.frames as f64);
        (self.sum, self.frames) = (0., 0);
    }

    fn loudness(&self) -> Option<f64> {
        let mean = |powers: &[f64]| powers.iter().sum::<f64>() / powers.len() as f64;
        let loud = |power: f64| -0.691 + 10. * power.log10();
        let blocks = self
            .steps
            .windows(BLOCK.min(self.steps.len()).max(1))
            .map(mean)
            .filter(|power| loud(*power) > SILENCE)
            .collect::<Vec<_>>();
        if blocks.is_empty() {
            return None;
        }
        let floor = loud(mean(&blocks)) - 10.;
        let heard = blocks
            .into_iter()
            .filter(|power| loud(*power) > floor)
            .collect::<Vec<_>>();
        Some(loud(mean(&heard)))
    }

    fn gain(mut self) -> f32 {
        if self.frames > self.step / 4 || self.steps.is_empty() && self.frames > 0 {
            self.end_step();
        }
        self.loudness().map_or(1., |loudness| {
            10f64
                .powf((WANTED - loudness).min(MOST) / 20.)
                .min(1. / self.peak) as f32
        })
    }
}

pub fn gain(source: &Source) -> Result<f32> {
    let mut meter = Meter::new(source.rate, source.channels);
    while meter.steps.len() < ENOUGH.as_millis() as usize / 100 {
        let Some(samples) = source.read()? else {
            break;
        };
        meter.hear(&samples);
    }
    Ok(meter.gain())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(level: f64, channels: u16, seconds: f64) -> Meter {
        let mut meter = Meter::new(48_000, channels);
        let top = 10f64.powf(level / 20.);
        let samples = (0..(seconds * 48_000.) as usize)
            .flat_map(|at| {
                let sample = (at as f64 * 997. * 2. * PI / 48_000.).sin() * top;
                vec![sample as f32; channels.into()]
            })
            .collect::<Vec<_>>();
        meter.hear(&samples);
        meter
    }

    fn decibels(gain: f32) -> f32 {
        20. * gain.log10()
    }

    #[test]
    fn loudness_is_measured_the_way_broadcasters_do() {
        for (channels, level) in [(1, -20.), (2, -20.), (2, -33.)] {
            let loudness = tone(level, channels, 3.).loudness().unwrap();
            assert!((loudness - level).abs() < 0.1, "{loudness} for {level}");
        }
    }

    #[test]
    fn loud_files_come_down_and_quiet_ones_up_without_clipping() {
        assert!((decibels(tone(-6., 2, 2.).gain()) + 12.).abs() < 0.1);
        assert!((decibels(tone(-24., 1, 2.).gain()) - 6.).abs() < 0.1);
        assert!((decibels(tone(-50., 1, 2.).gain()) - 12.).abs() < 0.1);
        let mut spiky = tone(-30., 1, 2.);
        spiky.hear(&[0.9]);
        assert!(spiky.gain() * 0.9 <= 1.);
    }

    #[test]
    fn a_very_short_sound_and_silence_have_an_answer() {
        assert!((decibels(tone(-24., 1, 0.05).gain()) - 6.).abs() < 1.5);
        assert_eq!(tone(-200., 2, 1.).gain(), 1.);
        assert_eq!(Meter::new(48_000, 2).gain(), 1.);
    }

    #[test]
    fn a_pause_does_not_make_a_sound_louder() {
        let mut meter = tone(-24., 1, 1.);
        meter.hear(&vec![0.; 48_000 * 4]);
        assert!((decibels(meter.gain()) - 6.7).abs() < 0.1);
    }
}
