use std::f64::consts::TAU;

const RATE: f64 = 44_100.;
const LOUDEST: f64 = 0.7;

fn made(seconds: f64, mut sample: impl FnMut(f64) -> f64) -> Vec<f64> {
    (0..(seconds * RATE) as usize)
        .map(|at| sample(at as f64 / RATE))
        .collect()
}

fn swell(at: f64, rise: f64, fall: f64) -> f64 {
    if at < 0. {
        return 0.;
    }
    (at / rise).min(1.) * (-(at - rise).max(0.) / fall).exp()
}

fn brass(at: f64, pitch: f64, bright: f64) -> f64 {
    let wobble = 1. + 0.003 * (at * 5.5 * TAU).sin();
    (1..=9)
        .map(|part| {
            let part = f64::from(part);
            (at * pitch * wobble * part * TAU).sin() * (-part / bright).exp()
        })
        .sum()
}

fn drum(at: f64, from: f64, to: f64) -> f64 {
    let turned = to * at + (from - to) * 0.05 * (1. - (-at.max(0.) / 0.05).exp());
    (turned * TAU).sin() * swell(at, 0.002, 0.11)
}

fn noise() -> impl FnMut() -> f64 {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut before = 0.;
    move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let now = seed as f64 / u64::MAX as f64 * 2. - 1.;
        let high = now - before;
        before = now;
        high
    }
}

fn bell() -> Vec<f64> {
    made(1.8, |at| {
        [
            (0.5, 0.35, 0.9),
            (1., 1., 0.6),
            (1.19, 0.35, 0.45),
            (2., 0.45, 0.35),
            (2.74, 0.25, 0.2),
            (4.07, 0.12, 0.1),
        ]
        .iter()
        .map(|(part, loud, fall)| (at * 830. * part * TAU).sin() * loud * swell(at, 0.002, *fall))
        .sum()
    })
}

fn pop() -> Vec<f64> {
    made(0.16, |at| {
        let turned = 380. * at + 9_000. * at * at / 2.;
        (turned * TAU).sin() * swell(at, 0.004, 0.028)
    })
}

fn tada() -> Vec<f64> {
    made(1.7, |at| {
        let chord = |notes: [f64; 4], at: f64, bright: f64| {
            notes
                .iter()
                .map(|note| brass(at, *note, bright))
                .sum::<f64>()
        };
        chord([196., 246.94, 293.66, 392.], at, 1.8) * swell(at, 0.015, 0.06)
            + chord([261.63, 329.63, 392., 523.25], at - 0.17, 2.4) * swell(at - 0.17, 0.02, 0.45)
    })
}

fn joke() -> Vec<f64> {
    let mut hiss = noise();
    made(1.7, |at| {
        drum(at, 260., 150.)
            + drum(at - 0.2, 210., 115.) * 1.1
            + drum(at - 0.5, 130., 55.)
            + hiss() * 0.45 * swell(at - 0.5, 0.002, 0.28)
    })
}

fn wrong() -> Vec<f64> {
    made(0.85, |at| {
        let note =
            |at: f64, fall| (brass(at, 155.56, 3.) + brass(at, 164.81, 3.)) * swell(at, 0.01, fall);
        note(at, 0.07) + note(at - 0.24, 0.16)
    })
}

fn wave(samples: &[f64]) -> Vec<u8> {
    let top = samples
        .iter()
        .fold(0f64, |top, sample| top.max(sample.abs()));
    let rest = (RATE * 0.02) as usize;
    let size = samples.len() as u32 * 2;
    let mut wave = b"RIFF".to_vec();
    wave.extend((36 + size).to_le_bytes());
    wave.extend(b"WAVEfmt ");
    wave.extend([16, 0, 0, 0, 1, 0, 1, 0]);
    wave.extend((RATE as u32).to_le_bytes());
    wave.extend((RATE as u32 * 2).to_le_bytes());
    wave.extend([2, 0, 16, 0]);
    wave.extend(b"data");
    wave.extend(size.to_le_bytes());
    wave.extend(samples.iter().enumerate().flat_map(|(at, sample)| {
        let ending = ((samples.len() - at) as f64 / rest as f64).min(1.);
        ((sample / top * LOUDEST * ending * f64::from(i16::MAX)) as i16).to_le_bytes()
    }));
    wave
}

pub fn all() -> [(&'static str, &'static str, Vec<u8>); 5] {
    [
        ("Bell", "bell", bell()),
        ("Pop", "sparkle", pop()),
        ("Ta-da", "star", tada()),
        ("Ba dum tss", "music", joke()),
        ("Wrong answer", "close", wrong()),
    ]
    .map(|(name, icon, samples)| (name, icon, wave(&samples)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sounds_made_in_code_start_and_end_quietly() {
        for (name, _, wave) in all() {
            let samples = wave[44..]
                .as_chunks()
                .0
                .iter()
                .map(|pair| i32::from(i16::from_le_bytes(*pair)).abs())
                .collect::<Vec<_>>();
            let loudest = *samples.iter().max().unwrap();
            assert!((22_000..=23_000).contains(&loudest), "{name}: {loudest}");
            assert!(
                samples[0] < 300 && samples[samples.len() - 1] < 300,
                "{name}"
            );
            assert!(samples.len() < 2 * RATE as usize, "{name}");
        }
    }
}
