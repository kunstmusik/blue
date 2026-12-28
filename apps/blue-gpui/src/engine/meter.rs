use blue_host::engine::{DynamicMeterBinding, DynamicMeters};
use std::{
    collections::HashSet,
    io::Read,
    sync::{Arc, Mutex},
};

pub(super) const REQUEST_ENV: &str = "BLUE_ENGINE_METER_REQUEST";
const MAX_STRIPS: usize = 256;
const MAX_OUTPUTS: u32 = 256;
const MAX_VALUES: usize = 4096;
const MAX_KEY_LEN: usize = 42;

pub(crate) fn meter_layout_supported(strips: usize, nchnls: u32) -> bool {
    (1..=MAX_STRIPS).contains(&strips)
        && (1..=MAX_OUTPUTS).contains(&nchnls)
        && strips * nchnls as usize <= MAX_VALUES
}

#[derive(Clone, Debug)]
pub(crate) struct MeterStrip {
    pub csd_key: String,
    pub strip_id: String,
}

/// Channel order and runtime strip identities from the exact playback snapshot.
#[derive(Debug)]
pub(crate) struct MeterLayout {
    document: String,
    revision: u32,
    nchnls: u32,
    strips: Vec<MeterStrip>,
    manifest: String,
}

impl MeterLayout {
    pub(crate) fn new(
        document: String,
        revision: u32,
        nchnls: u32,
        strips: Vec<MeterStrip>,
    ) -> Option<Self> {
        if !meter_layout_supported(strips.len(), nchnls) {
            return None;
        }
        let mut keys = HashSet::with_capacity(strips.len());
        let mut ids = HashSet::with_capacity(strips.len());
        let mut manifest = format!("1:{nchnls}:");
        for (index, strip) in strips.iter().enumerate() {
            let key = &strip.csd_key;
            if key.is_empty()
                || key.len() > MAX_KEY_LEN
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !keys.insert(key)
                || strip.strip_id.is_empty()
                || !ids.insert(&strip.strip_id)
            {
                return None;
            }
            if index != 0 {
                manifest.push(',');
            }
            manifest.push_str(key);
        }
        Some(Self {
            document,
            revision,
            nchnls,
            strips,
            manifest,
        })
    }
}

impl MeterLayout {
    pub(crate) fn document(&self) -> &str {
        &self.document
    }

    pub(crate) fn revision(&self) -> u32 {
        self.revision
    }

    pub(crate) fn nchnls(&self) -> u32 {
        self.nchnls
    }

    pub(crate) fn strips(&self) -> &[MeterStrip] {
        &self.strips
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MeterPassId {
    pub run: u64,
    pub pass: u64,
}

#[derive(Debug, Copy, Clone, Default, PartialEq)]
pub(crate) struct MeterLane {
    /// Normalized RMS in the latest complete window.
    pub rms: f32,
    /// Highest normalized sample peak across the windows covered by the
    /// latest engine packet. Under pressure it can cover several windows.
    pub peak: f32,
    /// Greatest normalized peak since consumption or clear.
    pub max_peak: f32,
}

#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub(crate) struct MeterFrame {
    /// New Subchannels follow the compiled strips and use a separate PUB clock.
    /// (first strip, sequence, invalidated through)
    pub dynamic: Option<(usize, u64, u64)>,
    pub pass: MeterPassId,
    pub layout: Arc<MeterLayout>,
    pub sequence: u64,
    /// Last accepted sequence before a defect, even if delivery recovered
    /// before the display polled. Each display compares its own cursor.
    pub invalidated_through: u64,
    /// Strip-major, with contiguous output lanes for each strip.
    pub lanes: Vec<MeterLane>,
}

#[derive(Debug)]
pub(crate) enum MeterObservation {
    /// No active playback pass.
    Idle,
    /// Audio is running without a stream. Enabled meters are unavailable,
    /// for example if the layout exceeded protocol limits.
    Unmetered,
    /// A pass was requested and no complete, valid reading has arrived.
    Unavailable {
        pass: MeterPassId,
        layout: Arc<MeterLayout>,
    },
    Data(MeterFrame),
}

#[derive(Default)]
struct Samples {
    returns: Returns,
    owners: std::sync::Weak<blue_data::project::LiveMixerRoutingOwners>,
    projection: Option<Arc<Projection>>,
    sequence: u64,
    invalidated_through: u64,
    lanes: Vec<MeterLane>,
}

// The engine keeps the original manifest and physical lane order for
// the life of the performance. Only the visible rows and clear keys change.
struct Projection {
    layout: Arc<MeterLayout>,
    physical: Vec<usize>,
}

impl Samples {
    fn visible<'a>(&'a self, base: &'a Arc<MeterLayout>) -> &'a Arc<MeterLayout> {
        self.projection.as_ref().map_or(base, |view| &view.layout)
    }

    // Stock lanes can retire but never return in the same pass. Undo
    // installs the replacement through the incarnation-keyed PUB stream.
    fn retire(
        &mut self,
        base: &Arc<MeterLayout>,
        keep: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        let previous = self.visible(base);
        let (physical, strips): (Vec<_>, Vec<_>) = base
            .strips
            .iter()
            .enumerate()
            .filter(|(_, strip)| keep(&strip.strip_id))
            .map(|(i, strip)| (i, strip.clone()))
            .unzip();
        if previous.strips.len() == strips.len() {
            return Ok(());
        }
        let make = |strips| {
            MeterLayout::new(base.document.clone(), base.revision, base.nchnls, strips)
                .map(Arc::new)
                .ok_or_else(|| "Invalid compiled Subchannel meter layout.".to_string())
        };
        let layout = make(strips)?;
        if let Some(old) = &self.returns.layout {
            let mut combined = layout.strips.clone();
            combined.extend_from_slice(&old.strips[previous.strips.len()..]);
            self.returns.layout = Some(make(combined)?);
        }
        self.projection = Some(Arc::new(Projection { layout, physical }));
        Ok(())
    }
}

#[derive(Default)]
struct Returns {
    bindings: Option<Arc<[DynamicMeterBinding]>>,
    layout: Option<Arc<MeterLayout>>,
    lanes: Vec<MeterLane>,
    sequence: u64,
    invalidated_through: u64,
}

impl Returns {
    fn invalidate(&mut self) {
        self.invalidated_through = self.sequence;
        self.lanes.clear();
        self.layout = None;
    }

    fn publish(&mut self, base: &MeterLayout, update: &DynamicMeters) -> Result<(), String> {
        let bindings = &update.bindings;
        if let Some(window) = &update.window {
            if window.sequence <= self.sequence {
                return Err("Stale Subchannel meter reading.".into());
            }
            if window.lanes.len() != bindings.len() * 2
                || window
                    .lanes
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite() || *v < 0.)
            {
                self.invalidate();
                return Err("Invalid Subchannel meter reading.".into());
            }
        }
        if update.unavailable {
            self.invalidate();
        }
        if !self
            .bindings
            .as_ref()
            .is_some_and(|last| Arc::ptr_eq(last, bindings))
            || update.window.is_some() && self.lanes.len() != bindings.len() * 2
        {
            if let Err(error) = self.rebind(base, bindings, update.window.is_some()) {
                self.invalidate();
                return Err(error);
            }
            self.bindings = Some(bindings.clone());
        }
        if let Some(window) = &update.window {
            self.sequence = window.sequence;
            accumulate(&mut self.lanes, window);
        }
        Ok(())
    }

    // Only a changed binding list or the first valid window after a change
    // needs new storage. Do not invent readings for newly installed owners.
    fn rebind(
        &mut self,
        base: &MeterLayout,
        bindings: &[DynamicMeterBinding],
        fresh: bool,
    ) -> Result<(), String> {
        let invalid = || "Invalid Subchannel meter layout.".to_string();
        if base.nchnls != 2 || bindings.len() > MAX_STRIPS - base.strips.len() {
            return Err(invalid());
        }
        let mut strips = base.strips.clone();
        let mut lanes = Vec::with_capacity(bindings.len() * 2);
        let mut slots = HashSet::new();
        for binding in bindings {
            if binding.incarnation == 0 || !slots.insert(binding.token) {
                return Err(invalid());
            }
            let key = format!("route_{}_{}", binding.token, binding.incarnation);
            let previous = self.layout.as_ref().and_then(|old| {
                old.strips[base.strips.len()..]
                    .iter()
                    .position(|strip| strip.strip_id == binding.owner && strip.csd_key == key)
            });
            if let Some(i) = previous {
                lanes.extend_from_slice(&self.lanes[i * 2..i * 2 + 2]);
            } else if fresh {
                lanes.extend([MeterLane::default(); 2]);
            } else {
                continue;
            }
            strips.push(MeterStrip {
                strip_id: binding.owner.clone(),
                csd_key: key,
            });
        }
        self.layout = if lanes.is_empty() {
            None
        } else {
            Some(Arc::new(
                MeterLayout::new(base.document.clone(), base.revision, 2, strips)
                    .ok_or_else(invalid)?,
            ))
        };
        self.lanes = lanes;
        Ok(())
    }
}

fn accumulate(lanes: &mut [MeterLane], window: &blue_host::engine::MeterWindow) {
    for (lane, [rms, peak, maximum]) in lanes.iter_mut().zip(window.lanes.iter().copied()) {
        *lane = MeterLane {
            rms,
            peak,
            max_peak: lane.max_peak.max(maximum),
        };
    }
}

#[derive(Clone)]
pub(super) struct MeterPass {
    layout: Arc<MeterLayout>,
    id: MeterPassId,
    samples: Arc<Mutex<Samples>>,
}

impl MeterPass {
    pub(super) fn new(layout: MeterLayout, run: u64) -> Self {
        Self {
            layout: Arc::new(layout),
            id: MeterPassId { run, pass: 1 },
            samples: Arc::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn layout(&self) -> &MeterLayout {
        &self.layout
    }

    pub(super) fn bind_compiled(
        &self,
        owners: &Arc<blue_data::project::LiveMixerRoutingOwners>,
        compiled: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        let mut samples = self
            .samples
            .lock()
            .map_err(|_| "Meter reader is unavailable")?;
        let next = Arc::downgrade(owners);
        if samples.owners.ptr_eq(&next) {
            return Ok(());
        }
        let mut active: HashSet<_> = owners.active_subchannels().map(|(id, _, _)| id).collect();
        let bindings = owners
            .fresh_returns()
            .map(|(id, token, incarnation)| {
                active.remove(id);
                DynamicMeterBinding {
                    owner: id.to_owned(),
                    token,
                    incarnation,
                }
            })
            .collect();
        samples.retire(&self.layout, |id| !compiled(id) || active.contains(id))?;
        // Retire stale key/clear pairs at acknowledgement even if the next
        // PUB packet has not arrived. Keep independent surviving lanes.
        let base = samples.visible(&self.layout).clone();
        samples.returns.publish(
            &base,
            &DynamicMeters {
                bindings,
                window: None,
                unavailable: false,
            },
        )?;
        samples.owners = next;
        Ok(())
    }

    pub(super) fn next(&self) -> Option<Self> {
        let samples = self.samples.lock().ok()?;
        Some(Self {
            layout: self.layout.clone(),
            id: MeterPassId {
                run: self.id.run,
                pass: self.id.pass.checked_add(1)?,
            },
            samples: Arc::new(Mutex::new(Samples {
                owners: samples.owners.clone(),
                projection: samples.projection.clone(),
                ..Samples::default()
            })),
        })
    }

    pub(super) fn manifest(&self) -> &str {
        &self.layout.manifest
    }

    pub(super) fn publish(&self, window: &blue_host::engine::MeterWindow) -> Result<(), String> {
        let mut samples = self
            .samples
            .lock()
            .map_err(|_| "Meter reader is unavailable")?;
        let count = self.layout.strips.len() * self.layout.nchnls as usize;
        if window.lanes.len() != count || window.sequence <= samples.sequence {
            return Err("Stale or mismatched meter reading.".into());
        }
        samples.lanes.resize(count, MeterLane::default());
        accumulate(&mut samples.lanes, window);
        samples.sequence = window.sequence;

        Ok(())
    }

    pub(super) fn publish_dynamic(&self, update: &DynamicMeters) -> Result<(), String> {
        let mut samples = self
            .samples
            .lock()
            .map_err(|_| "Meter reader is unavailable")?;
        let base = samples.visible(&self.layout).clone();
        samples.returns.publish(&base, update)
    }

    pub(super) fn read(&self, mut pipe: impl Read) {
        // Expect the exact bounded handshake. No size or offset from the child
        // controls allocation or the attribution of a sample to a strip.
        let manifest = self.manifest().as_bytes();
        let mut header = vec![0; manifest.len() + 1];
        if pipe.read_exact(&mut header).is_err()
            || header[..manifest.len()] != *manifest
            || header[manifest.len()] != b'\n'
        {
            return;
        }
        let count = self.layout.nchnls as usize * self.layout.strips.len();
        let trailer = 8 + count * 8;
        let mut bytes = vec![0; trailer + 8];
        let mut levels = vec![(0., 0.); count];
        loop {
            // A clean end after a complete packet may precede the Player's last
            // poll. Preserve it. Never leave old levels live on a broken stream.
            let received = match pipe.read(&mut bytes) {
                Ok(0) => return,
                Ok(n) => n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.invalidate();
                    return;
                }
            };
            if pipe.read_exact(&mut bytes[received..]).is_err() {
                self.invalidate();
                return;
            }
            let sequence = u64::from_le_bytes(bytes[..8].try_into().unwrap());
            // Never treat the next frame's sequence as an absent lane. An
            // invalid boundary leaves no reliable point to resume decoding.
            if bytes[trailer..] != (!sequence).to_le_bytes() {
                self.invalidate();
                return;
            }
            if sequence == 0 || !decode_levels(&bytes[8..trailer], &mut levels) {
                continue;
            }
            let Ok(mut samples) = self.samples.lock() else {
                return;
            };
            if sequence <= samples.sequence {
                continue;
            }
            samples.lanes.resize(count, MeterLane::default());
            for (lane, &(rms, peak)) in samples.lanes.iter_mut().zip(&levels) {
                *lane = MeterLane {
                    rms,
                    peak,
                    max_peak: lane.max_peak.max(peak),
                };
            }
            samples.sequence = sequence;
        }
    }

    pub(super) fn invalidate(&self) {
        if let Ok(mut samples) = self.samples.lock() {
            // A defect clears every reading, including held peaks. Only a
            // new pass may accept an earlier sequence number again.
            samples.invalidated_through = samples.sequence;
            samples.lanes.clear();
            samples.returns.invalidate();
        }
    }

    // The current pass owns all consumption. A frame retains the latest values,
    // and each consume transfers the independent lane maxima accumulated since
    // the preceding consume. Repeated reads of one sequence add no peak.
    pub(super) fn consume(&self) -> MeterObservation {
        if let Ok(mut samples) = self.samples.lock() {
            let layout = samples.visible(&self.layout).clone();
            if samples.lanes.is_empty() {
                return MeterObservation::Unavailable {
                    pass: self.id,
                    layout,
                };
            }
            let mut lanes = if let Some(view) = &samples.projection {
                let width = layout.nchnls as usize;
                view.physical
                    .iter()
                    .flat_map(|&i| samples.lanes[i * width..(i + 1) * width].iter().copied())
                    .collect()
            } else {
                samples.lanes.clone()
            };
            let returns = &mut samples.returns;
            lanes.extend_from_slice(&returns.lanes);
            for lane in &mut returns.lanes {
                lane.max_peak = 0.;
            }
            let result = MeterFrame {
                dynamic: returns.layout.as_ref().map(|_| {
                    (
                        layout.strips.len(),
                        returns.sequence,
                        returns.invalidated_through,
                    )
                }),
                pass: self.id,
                layout: returns.layout.clone().unwrap_or(layout),
                sequence: samples.sequence,
                invalidated_through: samples.invalidated_through,
                lanes,
            };
            for lane in &mut samples.lanes {
                lane.max_peak = 0.;
            }
            return MeterObservation::Data(result);
        }
        MeterObservation::Unavailable {
            pass: self.id,
            layout: self.layout.clone(),
        }
    }

    #[cfg(test)]
    pub(super) fn return_key(&self, strip_id: &str) -> Option<String> {
        let samples = self.samples.lock().ok()?;
        samples.returns.layout.as_ref()?.strips[samples.visible(&self.layout).strips.len()..]
            .iter()
            .find(|s| s.strip_id == strip_id)
            .map(|s| s.csd_key.clone())
    }

    // Serialize clear against publication. The returned boundary lets the
    // display discard previously consumed peaks from the cleared strip.
    pub(super) fn clear_peaks(
        &self,
        pass: MeterPassId,
        strip_id: &str,
        csd_key: &str,
    ) -> Option<u64> {
        if self.id != pass {
            return None;
        }
        let mut samples = self.samples.lock().ok()?;
        if let Some(layout) = &samples.returns.layout
            && let Some(strip) = layout.strips[samples.visible(&self.layout).strips.len()..]
                .iter()
                .position(|s| s.strip_id == strip_id && s.csd_key == csd_key)
        {
            for lane in &mut samples.returns.lanes[strip * 2..strip * 2 + 2] {
                lane.max_peak = 0.;
            }
            return Some(samples.returns.sequence);
        }
        let visible = samples
            .visible(&self.layout)
            .strips
            .iter()
            .position(|s| s.strip_id == strip_id && s.csd_key == csd_key)?;
        let strip = samples
            .projection
            .as_ref()
            .map_or(visible, |view| view.physical[visible]);
        let width = self.layout.nchnls as usize;
        if let Some(lanes) = samples.lanes.get_mut(strip * width..(strip + 1) * width) {
            for lane in lanes {
                lane.max_peak = 0.;
            }
        }
        Some(samples.sequence)
    }
}

fn decode_levels(bytes: &[u8], levels: &mut [(f32, f32)]) -> bool {
    for (pair, level) in bytes.as_chunks::<8>().0.iter().zip(levels) {
        let rms = f32::from_le_bytes(pair[..4].try_into().unwrap());
        let peak = f32::from_le_bytes(pair[4..].try_into().unwrap());
        if !rms.is_finite() || !peak.is_finite() || rms < 0. || peak < 0. {
            return false;
        }
        *level = (rms, peak);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    fn layout(keys: &[&str], nchnls: u32) -> Option<MeterLayout> {
        MeterLayout::new(
            "fixture".into(),
            11,
            nchnls,
            keys.iter()
                .enumerate()
                .map(|(number, key)| MeterStrip {
                    csd_key: (*key).into(),
                    strip_id: number.to_string(),
                })
                .collect(),
        )
    }

    fn meter_pass() -> MeterPass {
        MeterPass::new(layout(&["0", "sub_Master"], 2).unwrap(), 4)
    }

    fn packet(pass: &MeterPass, frames: &[(u64, [(f32, f32); 4])]) -> Vec<u8> {
        let mut bytes = pass.manifest().as_bytes().to_vec();
        bytes.push(b'\n');
        for (sequence, levels) in frames {
            bytes.extend_from_slice(&sequence.to_le_bytes());
            for (rms, peak) in levels {
                bytes.extend_from_slice(&rms.to_le_bytes());
                bytes.extend_from_slice(&peak.to_le_bytes());
            }
            bytes.extend_from_slice(&(!sequence).to_le_bytes());
        }
        bytes
    }

    fn data(pass: &MeterPass) -> MeterFrame {
        let observation = pass.consume();
        let MeterObservation::Data(frame) = observation else {
            panic!("expected valid data, got {observation:?}");
        };
        frame
    }

    fn returns(owners: &[(&str, u16, u64)], sequence: u64, levels: &[f32]) -> DynamicMeters {
        DynamicMeters {
            bindings: owners
                .iter()
                .map(|&(owner, token, incarnation)| DynamicMeterBinding {
                    owner: owner.to_owned(),
                    token,
                    incarnation,
                })
                .collect(),
            window: (sequence != 0).then(|| blue_host::engine::MeterWindow {
                sequence,
                lanes: levels.iter().map(|&v| [v, v, v]).collect(),
            }),
            unavailable: false,
        }
    }

    #[test]
    fn compiled_subchannel_rebind_preserves_survivors_and_rejects_retired_clears() {
        let pass = MeterPass::new(layout(&["source", "old", "other", "master"], 2).unwrap(), 7);
        let packet = |sequence, peak| blue_host::engine::MeterWindow {
            sequence,
            lanes: vec![[peak; 3]; 8],
        };
        pass.publish(&packet(1, 0.9)).unwrap();
        pass.publish_dynamic(&returns(&[("extra", 8, 2)], 1, &[0.6, 0.7]))
            .unwrap();
        pass.samples
            .lock()
            .unwrap()
            .retire(&pass.layout, |id| id != "1")
            .unwrap();
        assert_eq!(pass.clear_peaks(pass.id, "1", "old"), None);
        let reduced = data(&pass);
        assert_eq!(reduced.dynamic, Some((3, 1, 0)));
        assert_eq!(reduced.layout.strips[1].strip_id, "2");
        assert_eq!(reduced.lanes.len(), 8);
        assert_eq!(reduced.lanes[7].peak, 0.7);
        pass.publish(&packet(2, 1.2)).unwrap();
        let bindings = [("1", 1, 9), ("extra", 8, 2)];
        pass.publish_dynamic(&returns(&bindings, 0, &[])).unwrap();
        let waiting = data(&pass);
        assert_eq!(waiting.dynamic, Some((3, 1, 0)));
        assert_eq!(waiting.layout.strips[1].strip_id, "2");
        assert_eq!(waiting.lanes[2].max_peak, 1.2);
        assert_eq!(pass.clear_peaks(pass.id, "1", "route_1_9"), None);
        let mut stock = packet(3, 0.1);
        stock.lanes[2] = [1.4; 3]; // stale startup sample
        pass.publish(&stock).unwrap();
        pass.publish_dynamic(&returns(&bindings, 2, &[0., 0., 0.3, 0.4]))
            .unwrap();
        let restored = data(&pass);
        assert_eq!(restored.dynamic, Some((3, 2, 0)));
        assert_eq!(restored.lanes[6].max_peak, 0.);
        assert_eq!(restored.lanes[2].max_peak, 0.1);
        assert_eq!(pass.clear_peaks(pass.id, "1", "old"), None);
        assert_eq!(pass.clear_peaks(pass.id, "1", "route_1_9"), Some(2));
        let next = pass.next().unwrap();
        assert_eq!(next.clear_peaks(next.id, "1", "old"), None);
        assert_eq!(next.clear_peaks(next.id, "1", "route_1_9"), None);
    }

    #[test]
    fn return_peaks_follow_only_the_same_identity_and_incarnation() {
        let pass = meter_pass();
        let original = pass.manifest().to_owned();
        pass.read(packet(&pass, &[(37, [(0.25, 0.75); 4])]).as_slice());
        let a = ("a", 2, 1);
        let b = ("b", 3, 1);
        let initial = returns(&[a, b], 4, &[1., 0.5, 0.8, 1.2]);
        pass.publish_dynamic(&initial).unwrap();
        pass.publish_dynamic(&returns(&[b, a], 0, &[])).unwrap();
        assert_eq!(pass.clear_peaks(pass.id, "b", "route_3_1"), Some(4));
        let frame = data(&pass);
        assert_eq!(frame.sequence, 37);
        assert_eq!(frame.dynamic, Some((2, 4, 0)));
        assert_eq!(frame.layout.strips()[2].strip_id, "b");
        assert_eq!(frame.layout.strips()[3].csd_key, "route_2_1");
        assert_eq!(frame.lanes[0].max_peak, 0.75);
        assert_eq!(frame.lanes[4].max_peak, 0.);
        assert_eq!(frame.lanes[6].max_peak, 1.);
        assert_eq!(data(&pass).lanes[6].max_peak, 0.);
        pass.publish_dynamic(&returns(&[a, b], 5, &[2.; 4]))
            .unwrap();
        pass.publish_dynamic(&returns(&[("a", 2, 2), ("c", 3, 2)], 6, &[0.1; 4]))
            .unwrap();
        assert!(pass.publish_dynamic(&initial).is_err());
        // The worker has rebound the same strip before the display has polled.
        assert_eq!(pass.clear_peaks(pass.id, "a", "route_2_1"), None);
        let frame = data(&pass);
        assert_eq!(frame.layout.strips()[2].csd_key, "route_2_2");
        assert_eq!(frame.layout.strips()[3].strip_id, "c");
        assert_eq!(frame.lanes[6].max_peak, 0.1);
        assert_eq!(frame.lanes[4].max_peak, 0.1);
        assert_eq!(pass.clear_peaks(pass.id, "b", "route_3_1"), None);
        pass.publish_dynamic(&returns(&[], 0, &[])).unwrap();
        assert_eq!(data(&pass).lanes.len(), 4);
        assert_eq!(pass.manifest(), original);
        let next = pass.next().unwrap();
        next.read(packet(&next, &[(1, [(0., 0.); 4])]).as_slice());
        assert_eq!(next.clear_peaks(pass.id, "a", "route_2_2"), None);
        assert!(data(&next).dynamic.is_none());
    }

    #[test]
    fn invalid_dynamic_windows_retire_only_return_readings() {
        let pass = meter_pass();
        pass.read(packet(&pass, &[(1, [(0.25, 0.75); 4])]).as_slice());
        let bindings = [("room", 4, 1)];
        pass.publish_dynamic(&returns(&bindings, 91, &[1.; 2]))
            .unwrap();
        assert!(
            pass.publish_dynamic(&returns(&bindings, 92, &[f32::NAN; 2]))
                .is_err()
        );
        let frame = data(&pass);
        assert_eq!(frame.lanes.len(), 4);
        assert_eq!(frame.lanes[0].max_peak, 0.75);
        pass.publish_dynamic(&returns(&bindings, 93, &[0.2; 2]))
            .unwrap();
        let mut next = returns(&bindings, 94, &[0.1; 2]);
        next.unavailable = true;
        pass.publish_dynamic(&next).unwrap();
        let frame = data(&pass);
        assert_eq!(frame.dynamic, Some((2, 94, 93)));
        assert_eq!(frame.lanes[4].max_peak, 0.1);
    }

    #[test]
    fn request_checks_bounds_and_keys() {
        assert!(meter_layout_supported(256, 16));
        assert!(meter_layout_supported(16, 256));
        for (strips, nchnls) in [(0, 1), (1, 0), (257, 1), (1, 257), (17, 256)] {
            assert!(!meter_layout_supported(strips, nchnls));
        }
        for key in ["", "bad,key", "non_ascii_ý", "line\nbreak"] {
            assert!(layout(&[key], 1).is_none(), "{key:?}");
        }
        assert!(layout(&["same", "same"], 1).is_none());
        assert!(layout(&[&"a".repeat(42)], 1).is_some());
        assert!(layout(&[&"a".repeat(43)], 1).is_none());
        assert_eq!(meter_pass().manifest(), "1:2:0,sub_Master");
    }

    #[test]
    fn incomplete_or_mismatched_frames_cannot_supply_a_reading() {
        let valid = packet(&meter_pass(), &[(1, [(0.25, 1.); 4])]);
        for header in [
            "1:2:sub_Master,0\n",
            "1:2:0,sub_Child_\n",
            "1:3:0,sub_Master\n",
            "2:2:0,sub_Master\n",
            "1:2:0,sub_Master\r\n",
        ] {
            let pass = meter_pass();
            let input = [header.as_bytes(), &valid[pass.manifest().len() + 1..]].concat();
            pass.read(input.as_slice());
            assert!(matches!(
                pass.consume(),
                MeterObservation::Unavailable { .. }
            ));
        }
        for truncation in 1..valid.len() {
            let pass = meter_pass();
            pass.read(&valid[..truncation]);
            assert!(matches!(
                pass.consume(),
                MeterObservation::Unavailable { .. }
            ));
        }
    }

    #[test]
    fn a_broken_packet_retires_previously_valid_levels() {
        let pass = meter_pass();
        let levels = [(0.5, 1.); 4];
        let mut bytes = packet(&pass, &[(1, levels), (2, levels)]);
        let end = bytes.len();
        bytes[end - 1] ^= 1;
        for input in [&bytes[..end - 1], &bytes[..]] {
            pass.read(input);
            assert!(matches!(
                pass.consume(),
                MeterObservation::Unavailable { .. }
            ));
        }
    }

    #[test]
    fn a_missing_or_extra_lane_cannot_borrow_bytes_from_a_following_frame() {
        for add_lane in [false, true] {
            let pass = meter_pass();
            let mut bytes = packet(&pass, &[(1, [(0.5, 1.); 4]), (2, [(0.25, 0.5); 4])]);
            let offset = pass.manifest().len() + 1 + 8 + 3 * 8;
            if add_lane {
                bytes.splice(offset..offset, [0; 8]);
            } else {
                bytes.drain(offset..offset + 8);
            }
            pass.read(bytes.as_slice());
            assert!(matches!(
                pass.consume(),
                MeterObservation::Unavailable { .. }
            ));
        }
    }

    #[test]
    fn fragmented_frames_coalesce_per_lane_and_transfer_peaks_once() {
        struct Fragmented<'a>(&'a [u8]);

        impl Read for Fragmented<'_> {
            fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
                let len = out.len().min(3);
                self.0.read(&mut out[..len])
            }
        }

        let pass = meter_pass();
        let burst = [(0.5, 1.), (0.25, 0.75), (0.125, 0.5), (0.0625, 0.25)];
        let latest = [(0., 0.), (0.125, 0.25), (0., 0.), (0.25, 0.5)];
        let valid = packet(&pass, &[(1, burst), (3, latest)]);
        pass.read(Fragmented(&valid));
        let frame = data(&pass);
        assert_eq!(frame.sequence, 3);
        assert_eq!(frame.pass, MeterPassId { run: 4, pass: 1 });
        assert_eq!(frame.layout.document(), "fixture");
        assert_eq!(frame.layout.revision(), 11);
        assert_eq!(frame.layout.nchnls(), 2);
        assert_eq!(
            frame.lanes[0],
            MeterLane {
                rms: 0.,
                peak: 0.,
                max_peak: 1.
            }
        );
        assert_eq!(
            frame.lanes[1],
            MeterLane {
                rms: 0.125,
                peak: 0.25,
                max_peak: 0.75
            }
        );
        assert_eq!(frame.lanes[2].max_peak, 0.5);
        assert_eq!(frame.lanes[3].max_peak, 0.5);
        assert!(data(&pass).lanes.iter().all(|lane| lane.max_peak == 0.));
    }

    #[test]
    fn bad_levels_cannot_advance_sequence_or_overwrite_any_lane() {
        let pass = meter_pass();
        let valid = [(0.25, 0.5); 4];
        let mut frames = vec![(1, valid), (1, [(2., 2.); 4]), (0, [(2., 2.); 4])];
        for (rms, peak) in [(f32::NAN, 1.), (1., f32::INFINITY), (-1., 1.), (1., -1.)] {
            let mut invalid = [(2., 2.); 4];
            invalid[3] = (rms, peak);
            frames.push((u64::MAX, invalid));
        }
        frames.push((2, valid));
        pass.read(packet(&pass, &frames).as_slice());
        let frame = data(&pass);
        assert_eq!(frame.sequence, 2);
        assert_eq!(
            frame.lanes,
            vec![
                MeterLane {
                    rms: 0.25,
                    peak: 0.5,
                    max_peak: 0.5
                };
                4
            ]
        );
    }

    #[test]
    fn clear_uses_the_current_pass_and_preserves_other_strips() {
        let pass = meter_pass();
        let id = pass.id;
        pass.read(packet(&pass, &[(1, [(1., 1.); 4]), (3, [(0., 0.); 4])]).as_slice());
        assert_eq!(pass.clear_peaks(id, "missing", "0"), None);
        assert_eq!(pass.clear_peaks(id, "0", "0"), Some(3));
        assert_eq!(
            data(&pass)
                .lanes
                .iter()
                .map(|lane| lane.max_peak)
                .collect::<Vec<_>>(),
            [0., 0., 1., 1.]
        );
        pass.read(packet(&pass, &[(3, [(1., 1.); 4]), (4, [(0.5, 0.75); 4])]).as_slice());
        assert_eq!(data(&pass).lanes[0].max_peak, 0.75);

        let next = pass.next().unwrap();
        assert_eq!(next.clear_peaks(id, "0", "0"), None);
        pass.read(packet(&pass, &[(5, [(2., 2.); 4])]).as_slice());
        assert!(matches!(
            next.consume(),
            MeterObservation::Unavailable { .. }
        ));
        next.read(packet(&next, &[(1, [(0.5, 0.5); 4])]).as_slice());
        let frame = data(&next);
        assert_eq!(frame.sequence, 1);
        assert_eq!(frame.pass, MeterPassId { run: 4, pass: 2 });
        assert!(Arc::ptr_eq(&frame.layout, &pass.layout));
        assert_eq!(frame.lanes[0].max_peak, 0.5);
    }
}
