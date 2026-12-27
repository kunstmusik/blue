//! Run-local meter ballistics. The caller supplies time and the active pass.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::engine::{MeterFrame, MeterLane, MeterLayout, MeterPassId};

const AMP_FLOOR: f32 = 1e-5;
const SILENCE_DB: f32 = -100.;
const DECAY_DB_PER_SECOND: f32 = 20.;
const PEAK_HOLD: Duration = Duration::from_secs(1);
const CLIP_LATCH: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
pub(super) struct LaneDisplay {
    pub rms_db: f32,
    pub peak_db: f32,
    pub clipped: bool,
}

struct LaneState {
    display: LaneDisplay,
    target_rms_db: f32,
    hold_until: Option<Instant>,
    clip_until: Option<Instant>,
}

impl Default for LaneState {
    fn default() -> Self {
        Self {
            display: LaneDisplay {
                rms_db: f32::NEG_INFINITY,
                peak_db: f32::NEG_INFINITY,
                clipped: false,
            },
            target_rms_db: f32::NEG_INFINITY,
            hold_until: None,
            clip_until: None,
        }
    }
}

impl LaneState {
    fn advance(&mut self, from: Instant, now: Instant) -> bool {
        let before = self.display;
        let rms_seconds = now.duration_since(from).as_secs_f32();
        self.display.rms_db = decay(self.display.rms_db, self.target_rms_db, rms_seconds);

        let peak_decay_from = self.hold_until.map_or(from, |hold| from.max(hold));
        if now > peak_decay_from {
            self.display.peak_db = decay(
                self.display.peak_db,
                self.target_rms_db,
                now.duration_since(peak_decay_from).as_secs_f32(),
            );
        }
        if self.clip_until.is_some_and(|expires| now >= expires) {
            self.display.clipped = false;
            self.clip_until = None;
        }
        self.display != before
    }

    fn ingest(&mut self, sample: &MeterLane, allow_peak: bool, now: Instant) -> (bool, f32) {
        let before = self.display;
        self.target_rms_db = amp_to_db(sample.rms);
        self.display.rms_db = self.display.rms_db.max(self.target_rms_db);

        let mut peak_db = f32::NEG_INFINITY;
        if allow_peak {
            // A burst can arrive and fall silent before this consumer wakes.
            // Both the marker and latch must see the take-once per-lane maximum.
            let peak = sample.peak.max(sample.max_peak);
            peak_db = amp_to_db(peak);
            if peak_db.is_finite() && peak_db >= self.display.peak_db {
                self.display.peak_db = peak_db;
                self.hold_until = Some(now + PEAK_HOLD);
            }
            if peak_db >= 0. {
                self.display.clipped = true;
                self.clip_until = Some(now + CLIP_LATCH);
            }
        }
        (self.display != before, peak_db)
    }

    fn clear_peak(&mut self) -> bool {
        let before = self.display;
        self.display.peak_db = f32::NEG_INFINITY;
        self.display.clipped = false;
        self.hold_until = None;
        self.clip_until = None;
        self.display != before
    }

    fn needs_tick(&self) -> bool {
        self.display.rms_db > self.target_rms_db
            || self.display.peak_db > self.target_rms_db
            || self.display.clipped
    }
}

fn amp_to_db(amplitude: f32) -> f32 {
    if !amplitude.is_finite() || amplitude <= AMP_FLOOR {
        return f32::NEG_INFINITY;
    }
    // Keep the full-scale boundary accurate even for the nearest f32 below 1.
    (20. * f64::from(amplitude).log10()) as f32
}

fn decay(level: f32, target: f32, seconds: f32) -> f32 {
    if level <= target {
        return level;
    }
    let next = target.max(level - DECAY_DB_PER_SECOND * seconds);
    if target == f32::NEG_INFINITY && next <= SILENCE_DB {
        f32::NEG_INFINITY
    } else {
        next
    }
}

fn format_peak(db: f32) -> String {
    if db <= SILENCE_DB {
        return "-inf".into();
    }
    let text = format!("{db:.1}");
    if text == "-0.0" { "0.0".into() } else { text }
}

pub(super) struct StripDisplay {
    pub csd_key: String,
    lanes: Vec<LaneState>,
    max_peak_db: f32,
    numeric_peak: String,
    cleared_through: u64,
}

impl StripDisplay {
    fn new(csd_key: String, channels: usize) -> Self {
        Self {
            csd_key,
            lanes: (0..channels).map(|_| LaneState::default()).collect(),
            max_peak_db: f32::NEG_INFINITY,
            numeric_peak: "-inf".into(),
            cleared_through: 0,
        }
    }

    pub fn lanes(&self) -> impl ExactSizeIterator<Item = LaneDisplay> + '_ {
        self.lanes.iter().map(|lane| lane.display)
    }

    pub fn numeric_peak(&self) -> &str {
        &self.numeric_peak
    }

    pub fn is_clipped(&self) -> bool {
        self.lanes().any(|lane| lane.clipped)
    }

    fn set_numeric_peak(&mut self, db: f32) -> bool {
        if db == self.max_peak_db {
            return false;
        }
        self.max_peak_db = db;
        let formatted = format_peak(db);
        if self.numeric_peak == formatted {
            return false;
        }
        self.numeric_peak = formatted;
        true
    }

    fn ingest(&mut self, samples: &[MeterLane], sequence: u64, now: Instant) -> bool {
        let allow_peak = sequence > self.cleared_through;
        let mut changed = false;
        let mut max_peak = self.max_peak_db;
        for (lane, sample) in self.lanes.iter_mut().zip(samples) {
            let (lane_changed, lane_peak) = lane.ingest(sample, allow_peak, now);
            changed |= lane_changed;
            max_peak = max_peak.max(lane_peak);
        }
        changed | self.set_numeric_peak(max_peak)
    }

    fn clear(&mut self, through_sequence: u64) -> bool {
        self.cleared_through = self.cleared_through.max(through_sequence);
        let mut changed = self.set_numeric_peak(f32::NEG_INFINITY);
        for lane in &mut self.lanes {
            changed |= lane.clear_peak();
        }
        changed
    }
}

#[derive(Default)]
pub(super) struct MeterDisplay {
    binding: Option<(MeterPassId, Arc<MeterLayout>)>,
    sequence: u64,
    dynamic_sequence: u64,
    last_update: Option<Instant>,
    strips: HashMap<String, StripDisplay>,
    serial: u64,
}

impl MeterDisplay {
    pub fn bind(&mut self, pass: MeterPassId, layout: Arc<MeterLayout>) {
        if self.matches(pass, &layout) {
            return;
        }
        let same_pass = self.binding.as_ref().filter(|(current, old)| {
            *current == pass
                && old.document() == layout.document()
                && old.revision() == layout.revision()
                && old.nchnls() == layout.nchnls()
        });
        if same_pass.is_none() {
            self.sequence = 0;
            self.dynamic_sequence = 0;
            self.last_update = None;
        }
        let mut previous = std::mem::take(&mut self.strips);
        for strip in layout.strips() {
            let display = previous
                .remove(&strip.strip_id)
                .filter(|old| same_pass.is_some() && old.csd_key == strip.csd_key)
                .unwrap_or_else(|| {
                    StripDisplay::new(strip.csd_key.clone(), layout.nchnls() as usize)
                });
            self.strips.insert(strip.strip_id.clone(), display);
        }
        self.binding = Some((pass, layout));
        self.serial += 1;
    }

    pub fn reset(&mut self) {
        if self.binding.take().is_some() {
            self.sequence = 0;
            self.last_update = None;
            self.strips.clear();
            self.serial += 1;
        }
    }

    fn matches(&self, pass: MeterPassId, layout: &Arc<MeterLayout>) -> bool {
        self.binding
            .as_ref()
            .is_some_and(|(current, expected)| *current == pass && Arc::ptr_eq(expected, layout))
    }

    pub fn pass(&self) -> Option<MeterPassId> {
        self.binding.as_ref().map(|(pass, _)| *pass)
    }

    pub fn serial(&self) -> u64 {
        self.serial
    }

    pub fn strip(&self, strip_id: &str) -> Option<&StripDisplay> {
        self.strips.get(strip_id)
    }

    pub fn ingest(&mut self, frame: &MeterFrame, now: Instant) {
        let channels = frame.layout.nchnls() as usize;
        let (first_return, dynamic, invalidated) =
            frame.dynamic.unwrap_or((frame.layout.strips().len(), 0, 0));
        if !self.matches(frame.pass, &frame.layout)
            || (frame.sequence <= self.sequence && dynamic <= self.dynamic_sequence)
            || frame.lanes.len() != channels * frame.layout.strips().len()
        {
            return;
        }
        let now = self.last_update.map_or(now, |last| now.max(last));
        let mut changed = self.advance_levels(now);
        // The compiled request and dynamic PUB stream can wake on different
        // ticks. Neither may restart a peak hold on the other stream.
        for (index, (strip, samples)) in frame
            .layout
            .strips()
            .iter()
            .zip(frame.lanes.chunks_exact(channels))
            .enumerate()
        {
            let (sequence, prior, through) = if index < first_return {
                (frame.sequence, self.sequence, frame.invalidated_through)
            } else {
                (dynamic, self.dynamic_sequence, invalidated)
            };
            if sequence <= prior {
                continue;
            }
            if let Some(display) = self.strips.get_mut(&strip.strip_id) {
                // A defect can recover between polls. Preserve explicit
                // clears, but discard any ballistics from before the gap.
                if prior != 0 && prior <= through {
                    display.lanes.fill_with(LaneState::default);
                    display.set_numeric_peak(f32::NEG_INFINITY);
                    changed = true;
                }
                changed |= display.ingest(samples, sequence, now);
            }
        }
        self.sequence = self.sequence.max(frame.sequence);
        self.dynamic_sequence = self.dynamic_sequence.max(dynamic);
        self.serial += u64::from(changed);
    }

    pub fn advance(&mut self, now: Instant) {
        self.serial += u64::from(self.advance_levels(now));
    }

    fn advance_levels(&mut self, now: Instant) -> bool {
        if self.binding.is_none() || self.last_update.is_some_and(|last| now <= last) {
            return false;
        }
        let Some(last) = self.last_update.replace(now) else {
            return false;
        };
        let mut changed = false;
        for lane in self.strips.values_mut().flat_map(|strip| &mut strip.lanes) {
            changed |= lane.advance(last, now);
        }
        changed
    }

    pub fn needs_tick(&self) -> bool {
        self.strips
            .values()
            .flat_map(|strip| &strip.lanes)
            .any(LaneState::needs_tick)
    }

    pub fn clear_strip(&mut self, strip_id: &str, through_sequence: u64) {
        if let Some(strip) = self.strips.get_mut(strip_id) {
            self.serial += u64::from(strip.clear(through_sequence));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::MeterStrip;

    struct Fixture {
        display: MeterDisplay,
        start: Instant,
        layout: Arc<MeterLayout>,
        pass: MeterPassId,
    }

    impl Fixture {
        fn new(channels: u32) -> Self {
            let layout = Arc::new(
                MeterLayout::new(
                    "document".into(),
                    10,
                    channels,
                    ["instrument", "master"]
                        .into_iter()
                        .map(|id| MeterStrip {
                            csd_key: id.into(),
                            strip_id: id.into(),
                        })
                        .collect(),
                )
                .unwrap(),
            );
            let pass = MeterPassId { run: 10, pass: 1 };
            let mut display = MeterDisplay::default();
            display.bind(pass, layout.clone());
            Self {
                display,
                start: Instant::now(),
                layout,
                pass,
            }
        }

        fn frame(&self, sequence: u64, levels: &[(f32, f32, f32)]) -> MeterFrame {
            MeterFrame {
                dynamic: None,
                pass: self.pass,
                layout: self.layout.clone(),
                sequence,
                invalidated_through: 0,
                lanes: levels
                    .iter()
                    .map(|&(rms, peak, max_peak)| MeterLane {
                        rms,
                        peak,
                        max_peak,
                    })
                    .collect(),
            }
        }

        fn ingest(&mut self, millis: u64, sequence: u64, levels: &[(f32, f32, f32)]) {
            let frame = self.frame(sequence, levels);
            self.display
                .ingest(&frame, self.start + Duration::from_millis(millis));
        }

        fn advance(&mut self, millis: u64) {
            self.display
                .advance(self.start + Duration::from_millis(millis));
        }

        fn strip(&self, id: &str) -> &StripDisplay {
            self.display.strip(id).unwrap()
        }

        fn lanes(&self, id: &str) -> Vec<LaneDisplay> {
            self.strip(id).lanes().collect()
        }
    }

    #[test]
    fn topology_rebind_preserves_only_matching_strip_and_physical_key() {
        let mut f = Fixture::new(1);
        let layout = |pairs: &[(&str, &str)]| {
            Arc::new(
                MeterLayout::new(
                    "document".into(),
                    10,
                    1,
                    pairs
                        .iter()
                        .map(|&(strip_id, csd_key)| MeterStrip {
                            strip_id: strip_id.into(),
                            csd_key: csd_key.into(),
                        })
                        .collect(),
                )
                .unwrap(),
            )
        };
        f.ingest(0, 10, &[(1., 1., 1.); 2]);
        f.layout = layout(&[
            ("instrument", "instrument"),
            ("master", "master"),
            ("a", "route_2_1"),
            ("b", "route_3_1"),
        ]);
        f.display.bind(f.pass, f.layout.clone());
        assert!(f.strip("master").is_clipped());
        let mut first = f.frame(10, &[(1., 1., 1.); 4]);
        first.dynamic = Some((2, 1, 0));
        f.display.ingest(&first, f.start);
        assert!(f.strip("a").is_clipped());
        f.display.clear_strip("a", 1);
        let mut stock = f.frame(11, &[(1., 1., 1.); 4]);
        stock.dynamic = Some((2, 1, 0));
        f.display.ingest(&stock, f.start);
        assert!(!f.strip("a").is_clipped());
        f.layout = layout(&[
            ("instrument", "instrument"),
            ("master", "master"),
            ("b", "route_3_1"),
            ("a", "route_2_2"),
        ]);
        f.display.bind(f.pass, f.layout.clone());
        assert!(f.strip("b").is_clipped());
        assert_eq!(f.strip("a").numeric_peak(), "-inf");
        first.dynamic = Some((2, 3, 0));
        f.display.ingest(&first, f.start);
        assert_eq!(f.strip("a").numeric_peak(), "-inf");
        let mut fresh = f.frame(11, &[(0., 0., 0.); 4]);
        fresh.dynamic = Some((2, 2, 1));
        f.display.ingest(&fresh, f.start);
        assert!(!f.strip("b").is_clipped());
        assert!(f.strip("master").is_clipped());
    }

    #[test]
    fn recovery_between_polls_replaces_clips_holds_and_maxima_without_rearming_clears() {
        let mut f = Fixture::new(1);
        f.ingest(0, 1, &[(1., 1., 1.); 2]);
        assert!(f.strip("master").is_clipped());
        assert_eq!(f.strip("master").numeric_peak(), "0.0");

        // Frame 2 was never displayed. A fault retired it before frame
        // 3 arrived, then the user cleared the instrument before polling.
        f.display.clear_strip("instrument", 3);
        let mut fresh = f.frame(3, &[(0.125, 0.25, 0.25); 2]);
        fresh.invalidated_through = 2;
        let now = f.start + Duration::from_millis(50);
        f.display.ingest(&fresh, now);
        assert_eq!(f.strip("instrument").numeric_peak(), "-inf");
        assert_eq!(f.lanes("instrument")[0].peak_db, f32::NEG_INFINITY);
        assert_eq!(f.strip("master").numeric_peak(), "-12.0");
        assert!(!f.strip("master").is_clipped());
        let lane = &f.strip("master").lanes[0];
        assert_eq!(lane.display.rms_db, amp_to_db(0.125));
        assert_eq!(lane.display.peak_db, amp_to_db(0.25));
        assert_eq!(lane.hold_until, Some(now + PEAK_HOLD));
        assert_eq!(lane.clip_until, None);

        // The same boundary travels with later readings. It must not
        // erase the new hold, or suppress a newer instrument peak.
        let mut later = f.frame(4, &[(0.0625, 0.125, 0.125); 2]);
        later.invalidated_through = 2;
        f.display.ingest(&later, now + Duration::from_millis(50));
        assert_eq!(f.strip("master").numeric_peak(), "-12.0");
        assert_eq!(f.lanes("master")[0].peak_db, amp_to_db(0.25));
        assert_eq!(f.strip("instrument").numeric_peak(), "-18.1");

        // A fault immediately after the last displayed sequence counts too.
        later.sequence = 5;
        later.invalidated_through = 4;
        f.display.ingest(&later, now + Duration::from_millis(100));
        assert_eq!(f.strip("master").numeric_peak(), "-18.1");
        assert_eq!(f.lanes("master")[0].peak_db, amp_to_db(0.125));
    }

    #[test]
    fn distinguish_each_output_and_measure_the_absolute_highest_peak() {
        let mut f = Fixture::new(3);
        f.ingest(
            0,
            1,
            &[
                (0.125, 0.25, 0.25),
                (0.5, 1., 1.),
                (0., 0., 0.),
                (0.25, 0.5, 0.5),
                (0.125, 0.25, 0.25),
                (0.0625, 0.125, 0.125),
            ],
        );
        let instrument = f.lanes("instrument");
        assert!(instrument[0].rms_db < instrument[1].rms_db);
        assert_eq!(instrument[2].rms_db, f32::NEG_INFINITY);
        assert_eq!(instrument[1].peak_db, 0.);
        assert_eq!(
            instrument
                .iter()
                .map(|lane| lane.clipped)
                .collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
        assert_eq!(f.strip("master").numeric_peak(), "-6.0");
        assert!(!f.strip("master").is_clipped());
    }

    #[test]
    fn rms_and_peak_fall_at_twenty_db_per_second_after_hold() {
        let mut f = Fixture::new(1);
        f.ingest(0, 1, &[(1., 1., 1.), (0., 0., 0.)]);
        f.ingest(0, 2, &[(0., 0., 0.); 2]);

        f.advance(750);
        assert_eq!(f.lanes("instrument")[0].rms_db, -15.);
        assert_eq!(f.lanes("instrument")[0].peak_db, 0.);
        f.advance(1250);
        assert_eq!(f.lanes("instrument")[0].rms_db, -25.);
        assert_eq!(f.lanes("instrument")[0].peak_db, -5.);
        f.advance(1999);
        assert!(f.strip("instrument").is_clipped());
        f.advance(2000);
        assert!(!f.strip("instrument").is_clipped());

        f.advance(10_000);
        assert!(!f.display.needs_tick());
        assert_eq!(f.lanes("instrument")[0].rms_db, f32::NEG_INFINITY);
        assert_eq!(f.lanes("instrument")[0].peak_db, f32::NEG_INFINITY);
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
        let serial = f.display.serial();
        f.advance(11_000);
        assert_eq!(f.display.serial(), serial);
    }

    #[test]
    fn stationary_and_silent_frames_only_invalidate_when_display_changes() {
        let mut f = Fixture::new(1);
        let before = f.display.serial();
        f.ingest(0, 1, &[(0., 0., 0.); 2]);
        f.ingest(50, 3, &[(0., 0., 0.); 2]);
        assert_eq!(f.display.serial(), before);
        assert!(!f.display.needs_tick());

        let stationary = [(0.5, 0.5, 0.5); 2];
        f.ingest(100, 4, &stationary);
        let after = f.display.serial();
        assert_ne!(before, after);
        assert!(!f.display.needs_tick());
        f.ingest(200, 5, &stationary);
        f.advance(750);
        assert_eq!(f.display.serial(), after);
    }

    #[test]
    fn clear_ignores_queued_peaks_for_only_the_cleared_strip() {
        let mut f = Fixture::new(1);
        let burst = [(0.125, 0.25, 1.), (0., 0., 2.)];
        f.ingest(0, 8, &burst);
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
        assert_eq!(f.lanes("instrument")[0].peak_db, 0.);
        assert_eq!(f.strip("master").numeric_peak(), "6.0");
        let rms = f.lanes("instrument")[0].rms_db;

        f.display.clear_strip("instrument", 10);
        assert_eq!(f.lanes("instrument")[0].rms_db, rms);
        assert_eq!(f.lanes("instrument")[0].peak_db, f32::NEG_INFINITY);
        assert_eq!(f.strip("instrument").numeric_peak(), "-inf");
        assert!(!f.strip("instrument").is_clipped());

        for sequence in [7, 8, 9, 10] {
            f.ingest(20, sequence, &burst);
            assert_eq!(f.strip("instrument").numeric_peak(), "-inf");
            assert!(!f.strip("instrument").is_clipped());
            assert!(f.strip("master").is_clipped());
        }
        f.ingest(30, 11, &burst);
        assert!(f.strip("instrument").is_clipped());
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
        assert_eq!(f.strip("master").numeric_peak(), "6.0");
    }

    #[test]
    fn repeated_reads_of_one_sequence_cannot_restart_the_clip_timer() {
        let mut f = Fixture::new(1);
        let loud = [(0.5, 1., 1.); 2];
        f.ingest(0, 1, &loud);
        f.ingest(1900, 1, &loud);
        f.advance(2000);
        assert!(!f.strip("instrument").is_clipped());
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
    }

    #[test]
    fn binding_and_reset_reject_stale_and_partial_readings() {
        let mut f = Fixture::new(1);
        let loud = [(1., 1., 1.); 2];
        let old = f.frame(1, &loud);
        f.display.ingest(&old, f.start);
        f.display.bind(f.pass, f.layout.clone());
        assert!(f.strip("master").is_clipped());

        f.pass.pass += 1;
        f.display.bind(f.pass, f.layout.clone());
        assert_eq!(f.display.pass(), Some(f.pass));
        let serial = f.display.serial();
        f.display.ingest(&old, f.start);
        f.ingest(0, 1, &loud[..1]);
        assert_eq!(f.display.serial(), serial);
        assert_eq!(f.strip("master").numeric_peak(), "-inf");
        f.ingest(0, 1, &loud);
        assert_eq!(f.strip("master").numeric_peak(), "0.0");
        f.display.reset();
        assert!(f.display.pass().is_none());
        assert!(f.display.strip("master").is_none());
        assert!(!f.display.needs_tick());
    }

    #[test]
    fn floor_and_clip_use_the_absolute_normalized_reference() {
        let mut f = Fixture::new(2);
        let just_below = f32::from_bits(1_f32.to_bits() - 1);
        f.ingest(
            0,
            1,
            &[
                (AMP_FLOOR, AMP_FLOOR, AMP_FLOOR),
                (1.01 * AMP_FLOOR, just_below, just_below),
                (0., 1., 1.),
                (0., 0., 0.),
            ],
        );
        let instrument = f.lanes("instrument");
        assert_eq!(instrument[0].rms_db, f32::NEG_INFINITY);
        assert_eq!(instrument[0].peak_db, f32::NEG_INFINITY);
        assert!(instrument[1].rms_db > SILENCE_DB);
        assert_eq!(f.strip("instrument").numeric_peak(), "0.0");
        assert!(!f.strip("instrument").is_clipped());
        assert!(f.strip("master").is_clipped());
    }
}
