//! Narrow desktop view of the shared Score transport.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
pub(super) mod wire;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledTransport {
    Parked,
    Playing,
    Paused,
    Draining,
    Completed,
}

#[derive(Debug)]
pub struct ScheduledState {
    pub frame: u64,
    pub origin_frame: u64,
    pub run_token: u64,
    pub beat: f64,
    pub pass: u64,
    pub requested_revision: u32,
    pub applied_revision: u32,
    pub sample_rate: f64,
    pub ksmps: u32,
    pub transport: ScheduledTransport,
    pub output: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledApplied {
    pub revision: u32,
    pub frame: u64,
}
