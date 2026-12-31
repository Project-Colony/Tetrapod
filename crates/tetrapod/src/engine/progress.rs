//! How far a transfer is, how fast it goes and since when it is silent.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The bytes of a transfer, counted by the tasks that move them and read by the
/// engine.
pub struct Progress {
    started: Instant,
    bytes: AtomicU64,
    /// When something last moved, in milliseconds after `started`.
    moved: AtomicU64,
}

impl Progress {
    pub fn new() -> Self {
        Self::from(0)
    }

    /// With what had already arrived.
    pub fn from(bytes: u64) -> Self {
        Self {
            started: Instant::now(),
            bytes: AtomicU64::new(bytes),
            moved: AtomicU64::new(0),
        }
    }

    pub fn add(&self, bytes: u64) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        self.touch();
    }

    /// Takes back the bytes of a file that failed.
    pub fn take_back(&self, bytes: u64) {
        self.bytes.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Something happened, even without a byte: a file was opened or closed.
    pub fn touch(&self) {
        let now = self.started.elapsed().as_millis() as u64;
        self.moved.store(now, Ordering::Relaxed);
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// For how long nothing has moved.
    pub fn silence(&self) -> Duration {
        let moved = Duration::from_millis(self.moved.load(Ordering::Relaxed));
        self.started.elapsed().saturating_sub(moved)
    }
}

/// The speed over the last seconds: steady enough to read, quick enough to show
/// that something stopped.
#[derive(Default)]
pub struct Speed {
    samples: VecDeque<(Instant, u64)>,
}

/// How far back the speed looks.
const WINDOW: Duration = Duration::from_secs(3);

/// Below this, there is nothing to divide.
const SHORTEST: Duration = Duration::from_millis(300);

impl Speed {
    pub fn sample(&mut self, now: Instant, bytes: u64) {
        self.samples.push_back((now, bytes));
        // One sample older than the window is kept, to measure from.
        while self
            .samples
            .get(1)
            .is_some_and(|(at, _)| now.duration_since(*at) >= WINDOW)
        {
            self.samples.pop_front();
        }
    }

    /// Bytes per second.
    pub fn value(&self) -> Option<u64> {
        let (start, from) = self.samples.front()?;
        let (end, to) = self.samples.back()?;
        let time = end.duration_since(*start);
        (time >= SHORTEST).then(|| (to.saturating_sub(*from) as f64 / time.as_secs_f64()) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_follows_the_last_seconds() {
        let mut speed = Speed::default();
        let start = Instant::now();
        let mut bytes = 0;
        speed.sample(start, bytes);
        assert_eq!(speed.value(), None);
        for tenth in 1..=100 {
            bytes += 1_000_000;
            speed.sample(start + Duration::from_millis(100 * tenth), bytes);
        }
        assert_eq!(speed.value(), Some(10_000_000));
        for tenth in 101..=140 {
            speed.sample(start + Duration::from_millis(100 * tenth), bytes);
        }
        assert_eq!(speed.value(), Some(0), "stopped for four seconds");

        // A file that failed takes its bytes back.
        speed.sample(start + Duration::from_millis(14_100), bytes - 500_000);
        assert_eq!(speed.value(), Some(0));
    }

    #[test]
    fn silence_is_counted_from_the_last_move() {
        let progress = Progress::new();
        std::thread::sleep(Duration::from_millis(60));
        assert!(progress.silence() >= Duration::from_millis(50));
        progress.add(3);
        assert!(progress.silence() < Duration::from_millis(50));
        progress.take_back(2);
        assert_eq!(progress.bytes(), 1);
    }
}
