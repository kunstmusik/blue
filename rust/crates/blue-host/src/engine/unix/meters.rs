//! Advisory shared-session mixer meters on the peer. One pass reads meters
//! through one path, so this state only exists when the launch requested a
//! `shared_meters` layout. Frames come from the private PUB endpoint and any
//! content defect retires the readings instead of failing the transport.
use crate::engine::{EngineError, MeterWindow, observation::meter_manifest, protocol};

/// The receive buffer starts small and grows to the size a truncated read
/// reports, never beyond the protocol ceiling.
pub(super) const INITIAL_BUFFER: usize = 256;

/// The parsed `"1:{outputs}:{keys}"` layout: keys in request order, each
/// with `outputs` meter lanes.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Layout {
    keys: Vec<String>,
    outputs: usize,
}

impl Layout {
    fn lanes(&self) -> usize {
        self.keys.len() * self.outputs
    }
}

/// Key-mapped readings for one pass. `sequence` only ever advances on a
/// fully valid frame so a defect can never resurrect retired readings.
#[derive(Default)]
pub(super) struct Meters {
    layout: Option<Layout>,
    sequence: u64,
    pending: Option<MeterWindow>,
    unavailable: bool,
}

impl Meters {
    pub(super) fn configure(&mut self, manifest: &str) -> Result<(), EngineError> {
        let (outputs, keys) = meter_manifest(manifest)?;
        self.layout = Some(Layout { keys, outputs });
        Ok(())
    }

    /// Consume the pending window and the unavailability flag for the next
    /// observation. An unacknowledged defect stays visible to the caller.
    pub(super) fn take(&mut self) -> (Option<MeterWindow>, bool) {
        (self.pending.take(), std::mem::take(&mut self.unavailable))
    }

    /// Drop every reading at a transport transition. The sequence stays
    /// monotonic because the publisher keeps counting across a park.
    pub(super) fn retire(&mut self) {
        self.pending = None;
        self.unavailable = false;
    }

    fn defect(&mut self) {
        self.pending = None;
        self.unavailable = true;
    }

    /// A frame the peer could not read whole retires readings like any other
    /// defect, so the next observation reports meters unavailable instead of
    /// leaving the previous levels live.
    pub(super) fn unreadable(&mut self) {
        self.defect();
    }

    /// Validate one published frame and merge it into the pending window.
    /// A violation retires readings and marks the next observation
    /// unavailable without ever producing an error.
    pub(super) fn publish(&mut self, payload: &[u8]) {
        let Some(layout) = &self.layout else {
            return;
        };
        let Some(frame) = protocol::meter_frame(payload) else {
            return self.defect();
        };
        if frame.nchnls != layout.outputs
            || frame.sequence == 0
            || u64::from(frame.sequence) <= self.sequence
        {
            return self.defect();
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
                // Route meters and other foreign channels are skipped.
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
                    .map_or(peak, |old| old[2].max(peak));
                lanes.push([rms, peak, held]);
            }
        }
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
        meters.retire();
        assert_eq!(meters.take(), (None, false));
        meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
        assert!(meters.take().0.is_some());
        meters.publish(&valid(3, [0.5, 0.5], [0.5, 0.5]));
        assert!(meters.take().1);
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
