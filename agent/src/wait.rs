use std::time::{Duration, Instant};

pub const BETWEEN_ASKS: Duration = Duration::from_secs(1);

pub fn until(patience: Duration, done: impl FnMut() -> bool) -> bool {
    until_every(patience, Duration::from_millis(60), done)
}

pub fn until_every(patience: Duration, pause: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + patience;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(pause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_question_is_not_asked_again_at_once() {
        let mut asked = 0;
        assert!(!until_every(
            Duration::from_millis(100),
            Duration::from_millis(80),
            || {
                asked += 1;
                false
            }
        ));
        assert!(asked <= 3);
    }
}
