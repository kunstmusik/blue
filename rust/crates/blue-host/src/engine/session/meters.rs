//! Shared sessions read their full layout from PUB. An ordinary metered
//! routing pass uses PUB only for new Subchannels, alongside the separately
//! acknowledged stock window. Defective readings never stop the transport.
use crate::engine::{
    DynamicMeterBinding, DynamicMeters, EngineError, MeterWindow, observation::meter_manifest,
    protocol,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// One publication interval at the engine's 36 Hz cap.
const PUBLICATION_INTERVAL: Duration = Duration::from_millis(30);

/// The receive buffer starts small and grows to the size a truncated read
/// reports, never beyond the protocol ceiling.
pub(super) const INITIAL_BUFFER: usize = 256;
const MAX_ENTRIES: usize = 512;
pub(super) const STEREO_BUFFER: usize = 8 + MAX_ENTRIES * (64 + 2 * 16);
// Allow in-flight PUB data to drain, but never retain a silent stream
// indefinitely while the independent stock meter request still succeeds.
const RETURN_TIMEOUT: Duration = Duration::from_millis(250);

/// The parsed `"1:{outputs}:{keys}"` layout: keys in request order, each
/// with `outputs` meter lanes.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Layout {
    keys: Vec<String>,
    outputs: usize,
}

impl Layout {
    fn matches_returns(&self, frame: &protocol::MeterFrame<'_>, compiled: &[String]) -> bool {
        let mut seen = vec![false; self.keys.len()];
        for index in 0..frame.count() {
            let Some(entry) = frame.entry(index) else {
                return false;
            };
            if !entry.key.starts_with(b"route_")
                || compiled.iter().any(|k| k.as_bytes() == entry.key)
            {
                continue;
            }
            let Some(slot) = self.keys.iter().position(|key| key.as_bytes() == entry.key) else {
                return false;
            };
            if std::mem::replace(&mut seen[slot], true)
                || entry
                    .rms
                    .chunks_exact(8)
                    .chain(entry.peak.chunks_exact(8))
                    .any(|bytes| {
                        let value = f64::from_le_bytes(bytes.try_into().unwrap());
                        value < 0. || !(value as f32).is_finite()
                    })
            {
                return false;
            }
        }
        seen.into_iter().all(|found| found)
    }

    fn lanes(&self) -> usize {
        self.keys.len() * self.outputs
    }
}

/// Key-mapped readings for one pass. The sequence floor belongs to the
/// subscription. Each pending window keeps its own last valid reading.
#[derive(Default)]
pub(super) struct Meters {
    layout: Option<Layout>,
    dynamic: Option<Arc<[DynamicMeterBinding]>>,
    // Several acknowledgements may arrive between two PUB frames.
    previous: std::collections::VecDeque<Layout>,
    // Undelivered maxima, in current binding order. No synthetic samples
    // or previous RMS values are exposed while waiting for the first frame.
    carried: Vec<f32>,
    // The native publisher also reports reserved startup slots, whose
    // actual peaks belong to the stock subscription.
    compiled_returns: Vec<String>,
    return_timeout: Duration,
    return_deadline: Option<Instant>,
    sequence: u64,
    pending: Option<MeterWindow>,
    unavailable: bool,
    /// Frames are discarded until a drain that starts at this time finishes.
    discard_until: Option<Instant>,
    /// The run token and rendering state of the last shared snapshot.
    observed: Option<(u64, bool)>,
}

impl Meters {
    pub(super) fn configure(&mut self, manifest: &str) -> Result<(), EngineError> {
        let (outputs, keys) = meter_manifest(manifest)?;
        self.layout = Some(Layout { keys, outputs });
        Ok(())
    }

    pub(super) fn compiled_returns(&mut self, slots: impl Iterator<Item = (u16, u64)>) {
        self.compiled_returns = slots
            .map(|(slot, incarnation)| format!("route_{slot}_{incarnation}"))
            .collect();
    }

    /// PUB is throttled and only advances on a new audio block. Allow
    /// three blocks even at slow control rates before retiring the display.
    pub(super) fn return_clock(&mut self, rate: u32, ksmps: u32) {
        self.return_timeout =
            Duration::from_secs_f64(3. * f64::from(ksmps) / f64::from(rate.max(1)));
    }

    /// Rebind only at authenticated adoption. Never carry a pending peak
    /// across a replacement, even if Undo restores the original project ID.
    pub(super) fn bind_returns<'a>(&mut self, owners: impl Iterator<Item = (&'a str, u16, u64)>) {
        let mut bindings: Vec<_> = owners
            .map(|(owner, token, incarnation)| DynamicMeterBinding {
                owner: owner.into(),
                token,
                incarnation,
            })
            .collect();
        bindings.sort_unstable_by_key(|b| b.token);
        if self.dynamic.as_deref() == Some(bindings.as_slice()) {
            return;
        }
        let old = self.dynamic.as_deref().unwrap_or_default();
        let mut carried = vec![0.; bindings.len() * 2];
        for (i, binding) in bindings.iter().enumerate() {
            let Some(j) = old.iter().position(|prior| prior == binding) else {
                continue;
            };
            for lane in 0..2 {
                let index = j * 2 + lane;
                carried[2 * i + lane] = self
                    .pending
                    .as_ref()
                    .map(|w| w.lanes[index][2])
                    .or_else(|| self.carried.get(index).copied())
                    .unwrap_or_default();
            }
        }
        self.pending = None;
        self.carried = carried;
        if let Some(old) = self.layout.take() {
            // Allow for in-flight samples at 36 Hz or slow control rates.
            // Bound storage even when receipts outpace publications.
            if self.previous.len() == 16 {
                self.previous.pop_front();
            }
            self.previous.push_back(old);
        }
        if bindings.is_empty() {
            self.forget();
        } else {
            self.return_deadline
                .get_or_insert_with(|| Instant::now() + self.return_timeout.max(RETURN_TIMEOUT));
        }
        self.layout = (!bindings.is_empty()).then(|| Layout {
            outputs: 2,
            keys: bindings
                .iter()
                .map(|b| format!("route_{}_{}", b.token, b.incarnation))
                .collect(),
        });
        self.dynamic = Some(bindings.into());
    }

    pub(super) fn take_dynamic(&mut self) -> Option<DynamicMeters> {
        let bindings = self.dynamic.clone()?;
        let (window, unavailable) = self.take();
        Some(DynamicMeters {
            bindings,
            window,
            unavailable,
        })
    }

    /// Consume the pending window and the unavailability flag for the next
    /// observation. An unacknowledged defect stays visible to the caller.
    pub(super) fn take(&mut self) -> (Option<MeterWindow>, bool) {
        (self.pending.take(), std::mem::take(&mut self.unavailable))
    }

    /// Drop every reading at a transport transition, including frames still
    /// in transit. Replies and frames arrive on independent sockets.
    pub(super) fn retire(&mut self, now: Instant) {
        self.forget();
        self.discard_until = Some(now + PUBLICATION_INTERVAL);
    }

    fn forget(&mut self) {
        self.previous.clear();
        self.carried.clear();
        self.return_deadline = None;
        self.pending = None;
        self.unavailable = false;
    }

    /// Readings for one shared snapshot. A new run or a run that stopped
    /// rendering is a transition. Staying stopped does not restart it.
    pub(super) fn observe(
        &mut self,
        run: u64,
        rendering: bool,
        now: Instant,
    ) -> (Option<MeterWindow>, bool) {
        self.sync_transport(run, rendering, now);
        self.take()
    }

    pub(super) fn sync_transport(&mut self, run: u64, rendering: bool, now: Instant) {
        let previous = self.observed.replace((run, rendering));
        if previous != Some((run, rendering))
            && (!rendering || previous.is_some_and(|(old, _)| old != run))
        {
            self.retire(now);
        } else if !rendering {
            self.forget();
        }
    }

    /// A subscriber drain that began at `started` has finished.
    pub(super) fn drained(&mut self, started: Instant) {
        if self.return_deadline.is_some_and(|until| started >= until) {
            self.defect();
        }
        if self.discard_until.is_some_and(|until| started >= until) {
            self.discard_until = None;
        }
    }

    fn defect(&mut self) {
        if self.discard_until.is_some() {
            return;
        }
        self.forget();
        self.unavailable = true;
    }

    /// A frame the peer could not read whole retires readings like any other
    /// defect, so the next observation reports meters unavailable instead of
    /// leaving the previous levels live.
    pub(super) fn unreadable(&mut self) {
        self.defect();
    }

    /// One PUB sequence covers both groups. Validate the payloads independently
    /// against the same prior floor, then advance both even if only one group
    /// accepted this frame. Never change a pending window's actual sequence.
    pub(super) fn publish_frame(&mut self, payload: &[u8], returns: Option<&mut Self>) {
        self.publish(payload);
        if let Some(returns) = returns {
            returns.publish(payload);
            self.sequence = self.sequence.max(returns.sequence);
            returns.sequence = self.sequence;
        }
    }

    /// Validate one published frame and merge it into the pending window.
    /// A violation retires readings and marks the next observation
    /// unavailable without ever producing an error.
    fn publish(&mut self, payload: &[u8]) {
        let Some(layout) = &self.layout else {
            return;
        };
        let Some(frame) = protocol::meter_frame(payload) else {
            return self.defect();
        };
        if frame.count() > MAX_ENTRIES
            || frame.nchnls != layout.outputs
            || frame.sequence == 0
            || u64::from(frame.sequence) <= self.sequence
        {
            return self.defect();
        }
        // The route receipt and PUB travel on independent sockets. Accept
        // no samples from a complete old topology. A partial current frame
        // or malformed surviving lane must still invalidate the readings.
        if self
            .previous
            .iter()
            .any(|old| old != layout && old.matches_returns(&frame, &self.compiled_returns))
        {
            self.sequence = u64::from(frame.sequence);
            return;
        }
        // Slot of each layout key inside the frame, in request order.
        let mut mapped: Vec<Option<Vec<(f32, f32)>>> = vec![None; layout.keys.len()];
        for index in 0..frame.count() {
            let Some(entry) = frame.entry(index) else {
                return self.defect();
            };
            let Some(slot) = layout
                .keys
                .iter()
                .position(|key| key.as_bytes() == entry.key)
            else {
                // Ordinary sessions skip extra channels. New Subchannels
                // require the exact physical layout, even after a removal.
                if self.dynamic.is_some()
                    && entry.key.starts_with(b"route_")
                    && !self
                        .compiled_returns
                        .iter()
                        .any(|k| k.as_bytes() == entry.key)
                {
                    return self.defect();
                }
                continue;
            };
            if mapped[slot].is_some() {
                return self.defect();
            }
            let mut readings = Vec::with_capacity(layout.outputs);
            let lanes = entry
                .rms
                .chunks_exact(8)
                .zip(entry.peak.chunks_exact(8))
                .map(|(rms, peak)| {
                    // MeterFrame::entry slices both blocks to nchnls * 8.
                    let rms = f64::from_le_bytes(rms.try_into().unwrap());
                    let peak = f64::from_le_bytes(peak.try_into().unwrap());
                    (rms as f32, peak as f32)
                });
            for (rms, peak) in lanes.take(layout.outputs) {
                if !rms.is_finite() || rms < 0. || !peak.is_finite() || peak < 0. {
                    return self.defect();
                }
                readings.push((rms, peak));
            }
            if readings.len() != layout.outputs {
                return self.defect();
            }
            mapped[slot] = Some(readings);
        }
        if mapped.iter().any(Option::is_none) {
            return self.defect();
        }
        self.sequence = u64::from(frame.sequence);
        if self.discard_until.is_some() {
            return;
        }
        if self.dynamic.is_some() {
            self.previous.clear();
            self.return_deadline = Some(Instant::now() + self.return_timeout.max(RETURN_TIMEOUT));
        }
        let previous = self.pending.take();
        let mut lanes = Vec::with_capacity(layout.lanes());
        for (slot, readings) in mapped.iter().enumerate() {
            let Some(readings) = readings else {
                continue;
            };
            let base = slot * layout.outputs;
            for (lane, &(rms, peak)) in readings.iter().enumerate() {
                let held = previous
                    .as_ref()
                    .and_then(|window| window.lanes.get(base + lane))
                    .map_or(peak, |old| old[2].max(peak))
                    .max(self.carried.get(base + lane).copied().unwrap_or_default());
                lanes.push([rms, peak, held]);
            }
        }
        self.carried.clear();
        self.pending = Some(MeterWindow {
            sequence: self.sequence,
            lanes,
        });
    }
}

/// Grow the peer's meter receive buffer to a truncated read's reported size,
/// capped at the protocol ceiling. Returns true when the consumed frame must
/// be retired because it can no longer be parsed completely.
pub(super) fn grow_buffer(buffer: &mut Vec<u8>, reported: usize) -> bool {
    if reported <= buffer.len() {
        return false;
    }
    buffer.resize(reported.min(protocol::MAX_METER_FRAME), 0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 2] = ["0", "sub_Master"];

    fn layout() -> Meters {
        let mut meters = Meters::default();
        meters.configure("1:2:0,sub_Master").unwrap();
        meters
    }

    fn entry(key: &str, rms: &[f64], peak: &[f64], nchnls: u16) -> Vec<u8> {
        let mut bytes = vec![0; 64];
        bytes[..key.len()].copy_from_slice(key.as_bytes());
        for lane in 0..nchnls as usize {
            bytes.extend_from_slice(&rms.get(lane).copied().unwrap_or(0.).to_le_bytes());
        }
        for lane in 0..nchnls as usize {
            bytes.extend_from_slice(&peak.get(lane).copied().unwrap_or(0.).to_le_bytes());
        }
        bytes
    }

    fn frame(sequence: u32, nchnls: u16, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&sequence.to_le_bytes());
        bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&nchnls.to_le_bytes());
        bytes.extend(entries.concat());
        bytes
    }

    fn valid(sequence: u32, rms: [f64; 2], peak: [f64; 2]) -> Vec<u8> {
        frame(
            sequence,
            2,
            &[
                // Entries arrive in std::map order, not layout request order.
                entry(KEYS[1], &[rms[1], rms[0]], &[peak[1], peak[0]], 2),
                entry(KEYS[0], &rms, &peak, 2),
            ],
        )
    }

    #[test]
    fn shared_meter_sequence_prevents_delayed_peaks_after_either_group_rejects_a_frame() {
        let packet = |sequence, level, room| {
            frame(
                sequence,
                2,
                &[
                    entry(KEYS[0], &[level; 2], &[level; 2], 2),
                    entry("route_2_1", &[room; 2], &[room; 2], 2),
                    entry(KEYS[1], &[level; 2], &[level; 2], 2),
                ],
            )
        };
        for (source, room) in [(0.3, f64::NAN), (f64::NAN, 0.3)] {
            let mut stock = layout();
            let mut returns = Meters::default();
            returns.bind_returns([("room", 2, 1)].into_iter());
            for bytes in [
                packet(10, 0.1, 0.1),
                packet(12, source, room),
                packet(11, 1.2, 1.2),
                packet(13, 0.2, 0.2),
            ] {
                stock.publish_frame(&bytes, Some(&mut returns));
            }
            for group in [&mut stock, &mut returns] {
                let (window, bad) = group.take();
                assert!(bad);
                let window = window.unwrap();
                assert_eq!(window.sequence, 13);
                assert!(window.lanes.iter().all(|lane| lane[2] == 0.2));
            }
            // A transport rotation discards samples, not the subscription
            // floor. A wrapped sequence cannot restart an existing reader.
            let now = Instant::now();
            stock.retire(now);
            returns.retire(now);
            stock.publish_frame(&packet(u32::MAX, source, room), Some(&mut returns));
            stock.drained(now + PUBLICATION_INTERVAL);
            returns.drained(now + PUBLICATION_INTERVAL);
            for seq in [0, 1] {
                stock.publish_frame(&packet(seq, 1.2, 1.2), Some(&mut returns));
                assert_eq!(stock.take(), (None, true));
                assert_eq!(returns.take(), (None, true));
            }
        }
    }

    #[test]
    fn shared_returns_reject_stale_or_broken_lanes_without_losing_compiled_strips() {
        let mut stock = layout();
        let mut extra = Meters::default();
        let packet = |seq, key: &str, value| {
            frame(
                seq,
                2,
                &[
                    entry(KEYS[1], &[0.5; 2], &[0.8; 2], 2),
                    entry(key, &[value; 2], &[value; 2], 2),
                    entry(KEYS[0], &[0.3; 2], &[0.6; 2], 2),
                ],
            )
        };
        extra.bind_returns([("room", 2, 1)].into_iter());
        extra.publish(&packet(1, "route_2_1", 0.9));
        extra.bind_returns([("room", 2, 2)].into_iter());
        for bytes in [
            packet(2, "route_2_1", 0.9),
            packet(3, "route_2_2", f64::NAN),
            packet(4, "route_2_2", 0.2),
        ] {
            stock.publish_frame(&bytes, Some(&mut extra));
            let (window, bad) = stock.take();
            assert!(!bad);
            let window = window.unwrap();
            assert_eq!(window.lanes[0], [0.3, 0.6, 0.6]);
            assert_eq!(window.lanes[2], [0.5, 0.8, 0.8]);
            let update = extra.take_dynamic().unwrap();
            if window.sequence == 4 {
                assert_eq!(update.window.unwrap().lanes, [[0.2; 3]; 2]);
            } else {
                assert!(update.window.is_none());
            }
        }
        let now = Instant::now();
        extra.sync_transport(1, true, now);
        extra.publish(&packet(5, "route_2_2", 1.));
        extra.sync_transport(2, true, now);
        assert!(extra.take_dynamic().unwrap().window.is_none());
    }

    #[test]
    fn dynamic_binding_rejects_reused_slots_and_retires_stale_peaks() {
        let mut reader = Meters::default();
        assert!(reader.take_dynamic().is_none());
        let bind = [("room", 3, 1), ("hall", 2, 5)];
        reader.bind_returns(bind.into_iter());
        let room = entry("route_3_1", &[0.9, 0.4], &[1., 0.7], 2);
        let hall = entry("route_2_5", &[0.1, 0.2], &[0.2, 0.3], 2);
        reader.publish(&frame(10, 2, &[room.clone(), hall.clone()]));
        let first = reader.take_dynamic().unwrap();
        let lanes = first.window.unwrap().lanes;
        assert_eq!((lanes[0][0], lanes[2][0]), (0.1, 0.9));
        reader.publish(&frame(11, 2, &[room.clone(), hall]));
        reader.bind_returns(bind.into_iter().rev());
        assert!(Arc::ptr_eq(
            &first.bindings,
            reader.dynamic.as_ref().unwrap()
        ));
        reader.bind_returns(std::iter::empty());
        let empty = reader.take_dynamic().unwrap();
        assert!(empty.bindings.is_empty() && empty.window.is_none());
        reader.bind_returns([("room", 3, 6)].into_iter());
        let restored = entry("route_3_6", &[0.1, 0.05], &[0.15, 0.08], 2);
        for bad in [
            frame(11, 2, std::slice::from_ref(&restored)),
            frame(12, 2, &[room]),
            frame(13, 2, &[restored.clone(), restored.clone()]),
            frame(14, 2, &[entry("route_3_6", &[f64::NAN], &[0.], 2)]),
            frame(15, 1, &[entry("route_3_6", &[0.1], &[0.2], 1)]),
        ] {
            reader.publish(&bad);
            let rejected = reader.take_dynamic().unwrap();
            assert!(rejected.unavailable && rejected.window.is_none());
        }
        reader.publish(&frame(
            16,
            2,
            &[entry("sub_Master", &[1.], &[1.], 2), restored],
        ));
        let latest = reader.take_dynamic().unwrap();
        assert_eq!(latest.bindings[0].incarnation, 6);
        assert_eq!(latest.window.unwrap().lanes[0], [0.1, 0.15, 0.15]);
    }

    #[test]
    fn adding_a_return_keeps_the_survivors_pending_maximum_across_delayed_pub() {
        let mut reader = Meters::default();
        let room = ("room", 3, 1);
        let hall = ("hall", 2, 5);
        reader.bind_returns([room].into_iter());
        let quiet = entry("route_3_1", &[0.1, 0.2], &[0.2, 0.3], 2);
        reader.publish(&frame(
            1,
            2,
            &[entry("route_3_1", &[0.7, 0.1], &[1.2, 0.4], 2)],
        ));
        reader.bind_returns([room, hall].into_iter());
        reader.publish(&frame(2, 2, &[entry("route_3_1", &[1., 1.], &[2., 2.], 2)]));
        let waiting = reader.take_dynamic().unwrap();
        assert!(!waiting.unavailable && waiting.window.is_none());
        let other = entry("route_2_5", &[0.1, 0.1], &[0.4, 0.5], 2);
        reader.publish(&frame(3, 2, &[other.clone(), quiet.clone()]));
        let next = reader.take_dynamic().unwrap();
        assert!(!next.unavailable);
        let window = next.window.unwrap();
        assert_eq!(window.sequence, 3);
        assert_eq!(window.lanes[0], [0.1, 0.4, 0.4]);
        assert_eq!(window.lanes[2], [0.1, 0.2, 1.2]);
        assert_eq!(window.lanes[3], [0.2, 0.3, 0.4]);

        // Reuse Hall's physical slot. A delayed frame from the previous
        // graph and the old maximum must not reach its replacement.
        reader.publish(&frame(
            4,
            2,
            &[other.clone(), entry("route_3_1", &[0.2], &[1.1], 2)],
        ));
        reader.bind_returns([room, ("replacement", 2, 6)].into_iter());
        reader.publish(&frame(5, 2, &[other, quiet.clone()]));
        let new = entry("route_2_6", &[0.01], &[0.03], 2);
        reader.publish(&frame(6, 2, &[new.clone(), quiet.clone()]));
        let changed = reader.take_dynamic().unwrap();
        assert!(!changed.unavailable);
        let window = changed.window.unwrap();
        assert_eq!(window.lanes[0], [0.01, 0.03, 0.03]);
        assert_eq!(window.lanes[2], [0.1, 0.2, 1.1]);

        // After a removal, the complete old layout includes all surviving
        // keys. It is still not a reading for the newly adopted topology.
        reader.bind_returns([room].into_iter());
        reader.publish(&frame(7, 2, &[new, quiet]));
        let waiting = reader.take_dynamic().unwrap();
        assert!(!waiting.unavailable && waiting.window.is_none());
    }

    #[test]
    fn ignore_only_the_exact_reserved_return_alongside_a_fresh_meter() {
        let mut reader = Meters::default();
        reader.compiled_returns([(1, 7)].into_iter());
        let room = ("room", 3, 1);
        let reserved = entry("route_1_7", &[0.], &[0.], 2);
        let fresh = entry("route_3_1", &[0.1], &[0.5], 2);
        reader.bind_returns([room].into_iter());
        reader.publish(&frame(1, 2, &[reserved.clone(), fresh.clone()]));
        assert_eq!(reader.take().0.unwrap().lanes[0][2], 0.5);
        reader.bind_returns([room, ("other", 4, 2)].into_iter());
        reader.publish(&frame(2, 2, &[reserved.clone(), fresh.clone()]));
        assert_eq!(reader.take(), (None, false));
        let other = entry("route_4_2", &[0.1], &[0.2], 2);
        reader.publish(&frame(3, 2, &[reserved, fresh.clone(), other.clone()]));
        assert_eq!(reader.take().0.unwrap().lanes[2][2], 0.2);
        reader.publish(&frame(
            4,
            2,
            &[entry("route_1_8", &[0.], &[0.], 2), fresh, other],
        ));
        assert_eq!(reader.take(), (None, true));
    }

    #[test]
    fn rapid_return_edits_ignore_inflight_subsets_and_supersets() {
        let owners = [("a", 1, 1), ("b", 2, 1), ("c", 3, 1)];
        let samples = |n: usize, peak: f64| {
            (1..=n)
                .map(|slot| entry(&format!("route_{slot}_1"), &[0.1], &[peak], 2))
                .collect::<Vec<_>>()
        };
        for (initial, current) in [(1, 3), (3, 1)] {
            let mut reader = Meters::default();
            reader.bind_returns(owners[..initial].iter().copied());
            reader.publish(&frame(1, 2, &samples(initial, 1.1)));
            reader.bind_returns(owners[..2].iter().copied());
            reader.bind_returns(owners[..current].iter().copied());
            for (seq, count) in [(2, initial), (3, 2)] {
                reader.publish(&frame(seq, 2, &samples(count, 2.)));
                assert_eq!(reader.take(), (None, false));
            }
            reader.publish(&frame(4, 2, &samples(current, 0.2)));
            let (window, unavailable) = reader.take();
            assert!(!unavailable);
            assert_eq!(window.unwrap().lanes[0], [0.1, 0.2, 1.1]);
            // The first current sample closes the grace period.
            reader.publish(&frame(5, 2, &samples(initial, 2.)));
            assert_eq!(reader.take(), (None, true));
        }
    }

    #[test]
    fn missing_malformed_and_retired_transitions_never_resurrect_peaks() {
        let mut reader = Meters::default();
        let room = ("room", 3, 1);
        let hall = ("hall", 2, 5);
        let quiet = entry("route_3_1", &[0.1], &[0.2], 2);
        let other = entry("route_2_5", &[0.1], &[0.3], 2);
        reader.bind_returns([room].into_iter());
        reader.publish(&frame(1, 2, &[entry("route_3_1", &[0.7], &[1.2], 2)]));
        reader.bind_returns([room, hall].into_iter());
        let until = reader.return_deadline.unwrap();
        reader.publish(&frame(2, 2, std::slice::from_ref(&quiet)));
        reader.publish(&frame(3, 2, std::slice::from_ref(&quiet)));
        reader.drained(until);
        assert_eq!(reader.take(), (None, true));
        reader.publish(&frame(4, 2, &[quiet.clone(), other.clone()]));
        assert_eq!(reader.take().0.unwrap().lanes[2][2], 0.2);
        reader.bind_returns([room].into_iter());
        reader.bind_returns([room, hall].into_iter());
        reader.publish(&frame(5, 2, &[entry("route_3_1", &[f64::NAN], &[1.2], 2)]));
        assert_eq!(reader.take(), (None, true));
        reader.publish(&frame(
            6,
            2,
            &[entry("route_3_1", &[0.7], &[1.2], 2), other],
        ));
        reader.bind_returns([room].into_iter());
        let now = Instant::now();
        reader.retire(now);
        reader.drained(now + PUBLICATION_INTERVAL);
        reader.publish(&frame(7, 2, &[quiet]));
        assert_eq!(reader.take().0.unwrap().lanes[0][2], 0.2);
    }

    #[test]
    fn return_timeout_allows_slow_blocks_and_recurring_layouts() {
        let mut reader = Meters::default();
        reader.return_clock(8000, 4096);
        let owners = [("room", 3, 1), ("hall", 2, 5)];
        let now = Instant::now();
        reader.bind_returns(owners[..1].iter().copied());
        reader.bind_returns(owners.into_iter());
        reader.bind_returns(owners[..1].iter().copied());
        reader.drained(now + Duration::from_millis(512));
        assert_eq!(reader.take(), (None, false));
        reader.publish(&frame(1, 2, &[entry("route_3_1", &[0.1], &[0.2], 2)]));
        let deadline = reader.return_deadline.unwrap();
        assert!(deadline >= now + Duration::from_millis(1536));
        reader.drained(deadline - Duration::from_millis(1));
        assert_eq!(reader.take().0.unwrap().sequence, 1);
        reader.drained(deadline);
        assert_eq!(reader.take(), (None, true));
    }

    #[test]
    fn dynamic_buffer_fits_the_largest_stereo_publication() {
        let mut bytes = vec![0; STEREO_BUFFER];
        let entries = vec![entry("sub_Master", &[1.], &[1.], 2); 512];
        for count in [3, 4, 512] {
            let payload = frame(1, 2, &entries[..count]);
            assert!(!grow_buffer(&mut bytes, payload.len()));
        }
    }

    #[test]
    fn valid_frames_map_entries_into_layout_request_order() {
        let mut meters = layout();
        meters.publish(&[0; 8]);
        assert_eq!(meters.take(), (None, true));
        meters.publish(&valid(1, [0.25, 0.5], [0.5, 0.75]));
        let (window, unavailable) = meters.take();
        assert!(!unavailable);
        let window = window.unwrap();
        assert_eq!(window.sequence, 1);
        assert_eq!(
            window.lanes,
            [
                [0.25f32, 0.5, 0.5],
                [0.5f32, 0.75, 0.75],
                [0.5f32, 0.75, 0.75],
                [0.25f32, 0.5, 0.5]
            ]
        );
        assert_eq!(meters.take(), (None, false));
    }

    #[test]
    fn the_pending_window_holds_the_interval_peak_per_lane() {
        let mut meters = layout();
        meters.publish(&valid(1, [0.25, 0.5], [0.5, 0.75]));
        meters.publish(&valid(2, [0.1, 0.2], [0.2, 0.25]));
        meters.publish(&frame(
            3,
            2,
            &[
                entry(KEYS[1], &[0., 0.], &[0., 0.9], 2),
                entry(KEYS[0], &[0., 0.], &[0., 0.9], 2),
            ],
        ));
        let (window, _) = meters.take();
        let window = window.unwrap();
        assert_eq!(window.sequence, 3);
        // The interval maximum belongs to each layout lane, not to the last
        // pushed lane across a key boundary.
        assert_eq!(window.lanes[0], [0f32, 0., 0.5]);
        assert_eq!(window.lanes[1], [0f32, 0.9, 0.9]);
        assert_eq!(window.lanes[2], [0f32, 0., 0.75]);
        assert_eq!(window.lanes[3], [0f32, 0.9, 0.9]);
        assert_eq!(meters.take().0, None);
        meters.publish(&valid(4, [1., 1.], [1., 1.]));
        let window = meters.take().0.unwrap();
        assert!(window.lanes.iter().all(|lane| lane[2] == 1.));
    }

    #[test]
    fn every_defect_retires_readings_and_keeps_the_sequence() {
        let truncated = {
            let mut frame = valid(2, [0.5, 0.5], [0.5, 0.5]);
            frame.truncate(frame.len() - 9);
            frame
        };
        let trailing = {
            let mut frame = valid(2, [0.5, 0.5], [0.5, 0.5]);
            frame.push(0);
            frame
        };
        let wrong_count = frame(
            2,
            1,
            &[
                entry(KEYS[1], &[0.5], &[0.5], 1),
                entry(KEYS[0], &[0.5], &[0.5], 1),
            ],
        );
        let duplicate = frame(
            2,
            2,
            &[
                entry(KEYS[0], &[0.5, 0.5], &[0.5, 0.5], 2),
                entry(KEYS[0], &[0.5, 0.5], &[0.5, 0.5], 2),
            ],
        );
        let missing = frame(
            2,
            2,
            &[
                entry(KEYS[0], &[0.5, 0.5], &[0.5, 0.5], 2),
                entry("route_0_1", &[0.5, 0.5], &[0.5, 0.5], 2),
            ],
        );
        let unknown_only = frame(2, 2, &[entry("route_0_1", &[0.5, 0.5], &[0.5, 0.5], 2)]);
        let defects = [
            truncated,
            trailing,
            wrong_count,
            duplicate,
            missing,
            unknown_only,
            frame(
                2,
                2,
                &[
                    entry(KEYS[1], &[f64::NAN, 0.5], &[0.5, 0.5], 2),
                    entry(KEYS[0], &[0.5, 0.5], &[0.5, 0.5], 2),
                ],
            ),
            frame(
                2,
                2,
                &[
                    entry(KEYS[1], &[0.5, 0.5], &[0.5, 0.5], 2),
                    entry(KEYS[0], &[0.5, 0.5], &[-1., 0.5], 2),
                ],
            ),
            // A finite f64 that overflows f32.
            frame(
                2,
                2,
                &[
                    entry(KEYS[1], &[1e300, 0.5], &[0.5, 0.5], 2),
                    entry(KEYS[0], &[0.5, 0.5], &[0.5, 0.5], 2),
                ],
            ),
            // Non-advancing and zero sequences.
            valid(1, [0.5, 0.5], [0.5, 0.5]),
            valid(0, [0.5, 0.5], [0.5, 0.5]),
        ];
        for defect in &defects {
            // A fresh baseline lets each defect fail for its own reason
            // rather than for a sequence the previous recovery advanced.
            let mut meters = layout();
            meters.publish(&valid(1, [0.25, 0.25], [0.25, 0.25]));
            assert!(meters.take().0.is_some());
            meters.publish(defect);
            let (window, unavailable) = meters.take();
            assert!(window.is_none(), "{defect:?}");
            assert!(unavailable);
            // A later valid frame still advances past the last accepted
            // sequence even after any defect.
            meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
            let (window, unavailable) = meters.take();
            assert!(!unavailable, "{defect:?}");
            assert_eq!(window.unwrap().sequence, 3);
        }
    }

    #[test]
    fn the_maximum_size_frame_maps_every_lane() {
        let keys: Vec<_> = (0..16).map(|index| format!("k{index:03}")).collect();
        let mut meters = Meters::default();
        meters
            .configure(&format!("1:256:{}", keys.join(",")))
            .unwrap();
        let mut entries = Vec::new();
        for key in &keys {
            let mut lanes = vec![0f64; 256];
            lanes[255] = 0.5;
            entries.push(entry(key, &lanes, &lanes, 256));
        }
        // Route meters fill the remaining frame entries.
        while entries.len() < 512 {
            let slot = entries.len();
            entries.push(entry(
                &format!("route_{slot}_1"),
                &[0.; 256],
                &[0.; 256],
                256,
            ));
        }
        let frame = frame(9, 256, &entries);
        assert_eq!(frame.len(), protocol::MAX_METER_FRAME);
        meters.publish(&frame);
        let (window, unavailable) = meters.take();
        assert!(!unavailable);
        let window = window.unwrap();
        assert_eq!(window.lanes.len(), 16 * 256);
        for (index, lane) in window.lanes.iter().enumerate() {
            // Only the last lane of every key carries the fixture signal.
            let expected = if index % 256 == 255 { 0.5 } else { 0. };
            assert_eq!(lane, &[expected; 3], "lane {index}");
        }
        assert_eq!(window.lanes[255][2], 0.5);
    }

    #[test]
    fn unconfigured_state_ignores_frames_and_configuration_is_validated() {
        let mut meters = Meters::default();
        meters.publish(&valid(1, [0.5, 0.5], [0.5, 0.5]));
        assert_eq!(meters.take(), (None, false));
        assert!(meters.configure("2:2:0").is_err());
        assert!(meters.configure("1:2:0,0").is_err());
        assert!(meters.configure("1:2:foreign/channel,other").is_err());
        assert!(meters.configure("1:0:0").is_err());
        assert_eq!(meters.layout, None);
    }

    #[test]
    fn retirement_drops_readings_but_not_the_sequence_baseline() {
        let mut meters = layout();
        meters.publish(&valid(1, [0.5, 0.5], [0.5, 0.5]));
        meters.publish(&valid(2, [0.5, 0.5], [0.5, 0.5]));
        let now = Instant::now();
        meters.retire(now);
        assert_eq!(meters.take(), (None, false));
        meters.drained(now + PUBLICATION_INTERVAL);
        meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
        assert!(meters.take().0.is_some());
        meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
        assert!(meters.take().1);
    }

    #[test]
    fn a_transition_discards_frames_until_a_late_enough_drain_finishes() {
        let mut meters = layout();
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        meters.retire(at(0));
        meters.publish(&valid(1, [0.9, 0.9], [0.9, 0.9]));
        meters.drained(at(29));
        meters.publish(&valid(2, [0.9, 0.9], [0.9, 0.9]));
        // Neither a defect nor an unreadable frame marks unavailability.
        meters.publish(&[0; 8]);
        meters.unreadable();
        // The first late enough drain still discards what it reads.
        meters.publish(&valid(3, [0.9, 0.9], [0.9, 0.9]));
        meters.drained(at(30));
        assert_eq!(meters.take(), (None, false));
        meters.publish(&valid(4, [0.5, 0.5], [0.5, 0.5]));
        let window = meters.take().0.unwrap();
        assert!(window.lanes.iter().all(|lane| lane[2] == 0.5));
        // Discarded frames advanced the sequence baseline.
        meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
        assert!(meters.take().1);
    }

    #[test]
    fn only_a_new_or_newly_stopped_run_is_a_transition() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut meters = layout();
        let mut sequence = 0;
        let mut publish = |meters: &mut Meters| {
            sequence += 1;
            meters.publish(&valid(sequence, [0.5, 0.5], [0.5, 0.5]));
        };
        publish(&mut meters);
        assert!(meters.observe(1, true, at(0)).0.is_some());
        publish(&mut meters);
        assert!(meters.observe(1, true, at(1)).0.is_some());
        // Natural completion on a session that keeps rendering.
        publish(&mut meters);
        assert_eq!(meters.observe(2, true, at(10)), (None, false));
        meters.drained(at(40));
        publish(&mut meters);
        assert!(meters.observe(2, true, at(41)).0.is_some());
        // A parked session retires once, however often it is polled.
        publish(&mut meters);
        assert_eq!(meters.observe(2, false, at(50)), (None, false));
        publish(&mut meters);
        assert_eq!(meters.observe(2, false, at(70)), (None, false));
        meters.drained(at(80));
        publish(&mut meters);
        assert!(meters.observe(2, true, at(81)).0.is_some());
    }

    #[test]
    fn the_receive_buffer_grows_to_the_reported_frame_size() {
        let mut buffer = vec![0; INITIAL_BUFFER];
        assert!(!grow_buffer(&mut buffer, INITIAL_BUFFER));
        assert!(!grow_buffer(&mut buffer, 8));
        assert!(grow_buffer(&mut buffer, INITIAL_BUFFER + 1));
        assert_eq!(buffer.len(), INITIAL_BUFFER + 1);
        assert!(grow_buffer(&mut buffer, protocol::MAX_METER_FRAME + 40));
        assert_eq!(buffer.len(), protocol::MAX_METER_FRAME);
    }
}
