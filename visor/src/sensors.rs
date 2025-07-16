use std::time::{Duration, Instant};

/// Sensors hooked up to the control circuit.
/// This data can be used by animations to produce interactive displays.
pub struct Sensors {
    /// Time at which the display started rendering.
    pub start_time: Instant,
    /// Current time (relative to `start_time`).
    pub timer: Instant,

    /// Time at which `geiger_count` was last reset.
    pub geiger_start: Instant,
    /// Number of Geiger counter clicks since `start_time`.
    pub geiger_count: u32,

    /// Volume measurement (as max difference between average and max amplitude).
    pub volume: u16,
}

impl Sensors {
    pub fn new() -> Self {
        let now = Instant::now();

        Self {
            start_time: now,
            timer: now,
            geiger_start: now,
            geiger_count: 0,
            volume: 0,
        }
    }

    /// Called when the Geiger counter clicks.
    pub fn count(&mut self) {
        self.geiger_count += 1;
    }

    /// Detected activity in mBq since the geiger counter was reset.
    pub fn mBq(&self) -> u32 {
        (self.geiger_count as u128 * 1000_000 /
            // Add 1ms to avoid division by 0.
            (1 + (self.timer - self.geiger_start).as_millis())) as u32
    }

    pub fn uptime(&self) -> Duration {
        self.timer - self.start_time
    }
}
