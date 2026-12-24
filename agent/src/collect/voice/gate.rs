use std::time::Duration;

pub const RATE: usize = 16_000;
const FRAME: usize = RATE / 50 * 2;
const MARGIN: usize = RATE / 5;
const FAINTEST: f32 = 0.001;
const STEADY: f32 = 1.5;
const ABOVE: f32 = 2.5;

#[derive(Default)]
pub struct Gate {
    sound: Vec<f32>,
    settled: usize,
    floor: f32,
    pub loudest: f32,
    voiced: usize,
    began: usize,
    ended: Option<usize>,
}

pub fn length(samples: usize) -> Duration {
    Duration::from_millis((samples * 1_000 / RATE) as u64)
}

fn samples(length: Duration) -> usize {
    length.as_millis() as usize * RATE / 1_000
}

impl Gate {
    pub fn add(&mut self, fresh: &[u8], close: bool) {
        for part in fresh.chunks(FRAME) {
            let from = self.sound.len();
            self.sound.extend(
                part.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|sample| f32::from(i16::from_le_bytes(*sample)) / 32_768.0),
            );
            let part = &self.sound[from..];
            let level = (part.iter().map(|sample| sample * sample).sum::<f32>()
                / part.len().max(1) as f32)
                .sqrt();
            self.loudest = self.loudest.max(level);
            self.floor += (level - self.floor)
                * match self.settled {
                    0 => 1.0,
                    1..RATE if level < self.floor => 1.0,
                    _ if level < self.floor && close => 0.1,
                    _ if level < self.floor => 0.003,
                    _ if level < self.floor * STEADY => 0.05,
                    _ => 0.002,
                };
            self.settled += part.len();
            if level > (self.floor * ABOVE).max(FAINTEST) {
                if self.ended.is_none() {
                    self.began = from;
                }
                self.voiced += self.sound.len() - from;
                self.ended = Some(self.sound.len());
            }
        }
    }

    pub fn spoke(&self) -> bool {
        self.ended.is_some()
    }

    pub fn ended(&self) -> usize {
        self.ended.unwrap_or_default()
    }

    pub fn long(&self) -> Duration {
        length(self.sound.len())
    }

    pub fn voiced(&self) -> Duration {
        length(self.voiced)
    }

    pub fn speech(&self) -> Duration {
        length(self.ended() - self.began)
    }

    pub fn quiet(&self) -> Duration {
        length(self.sound.len() - self.ended())
    }

    pub fn sound(&self) -> &[f32] {
        &self.sound
    }

    pub fn alone(&self) -> Vec<f32> {
        let from = self.began.saturating_sub(MARGIN);
        let to = (self.ended() + MARGIN).min(self.sound.len());
        self.sound[from..to].repeat(3)
    }

    pub fn keep(&mut self, last: Duration) {
        let gone = self.sound.len().saturating_sub(samples(last));
        self.sound.drain(..gone);
        self.ended = self.ended.and_then(|end| end.checked_sub(gone));
        self.began = self.began.saturating_sub(gone);
        if self.ended.is_none() {
            (self.began, self.voiced) = (0, 0);
        }
    }

    pub fn clear(&mut self) {
        self.sound.clear();
        self.ended = None;
        (self.began, self.voiced) = (0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(milliseconds: usize, loud: f32) -> Vec<u8> {
        (0..RATE / 1_000 * milliseconds)
            .flat_map(|at| {
                let wave = (at as f32 * 0.2).sin() * std::f32::consts::SQRT_2;
                ((wave * loud * 32_768.0) as i16).to_le_bytes()
            })
            .collect()
    }

    fn added(gate: &mut Gate, milliseconds: usize, loud: f32) {
        gate.add(&tone(milliseconds, loud), false);
    }

    #[test]
    fn a_pause_is_measured_from_the_last_word_and_a_steady_noise_is_not_speech() {
        let mut gate = Gate::default();
        added(&mut gate, 2_000, 0.004);
        assert!(!gate.spoke());
        gate.keep(Duration::from_millis(300));
        added(&mut gate, 800, 0.05);
        assert!(gate.spoke() && gate.quiet().is_zero());
        added(&mut gate, 400, 0.004);
        assert_eq!(gate.quiet(), Duration::from_millis(400));
        assert_eq!(gate.voiced(), Duration::from_millis(800));
        assert_eq!(length(gate.alone().len()), Duration::from_millis(3_600));
        gate.clear();
        assert!(!gate.spoke() && gate.long().is_zero());
    }

    #[test]
    fn someone_who_already_speaks_when_the_microphone_opens_is_heard_from_the_first_word() {
        let mut gate = Gate::default();
        for _ in 0..3 {
            gate.add(&tone(140, 0.05), true);
            gate.add(&tone(60, 0.004), true);
        }
        assert!(gate.spoke());
        assert_eq!(gate.long(), Duration::from_millis(600));
        assert!(gate.speech() >= Duration::from_millis(300));
    }

    #[test]
    fn a_voice_is_noticed_soon_after_the_music_was_lowered() {
        let mut gate = Gate::default();
        added(&mut gate, 8_000, 0.03);
        gate.clear();
        gate.add(&tone(500, 0.002), true);
        gate.add(&tone(400, 0.03), true);
        assert!(gate.spoke());
    }
}
