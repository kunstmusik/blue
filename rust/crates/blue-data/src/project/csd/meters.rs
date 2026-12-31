//! Render-local meter bindings, following @blue/data's mixer.ts and
//! csd-mixer-codegen.ts (MIT). The host resolves the stored indices against
//! the same project snapshot used for compilation.
use crate::project::mixer::{Mixer, bus_alias};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

/// Mixer strip kinds with separate stored index spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MeterChannelKind {
    Source,
    Sub,
    Master,
}

/// A strip and its compiled Csound channel key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterChannelBinding {
    pub kind: MeterChannelKind,
    pub csd_key: String,
    pub display_name: String,
    /// Index in the original source or return list. The master has no index.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_index: Option<usize>,
}

/// Meter layout belonging to one compiled CSD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterBindingMap {
    pub entries: Vec<MeterChannelBinding>,
    pub nchnls: u32,
}

const MASTER_KEY: &str = "sub_Master";
const MAX_SUB_KEY_BYTES: usize = 42;

impl MeterBindingMap {
    pub(super) fn for_mixer(mixer: &Mixer, nchnls: u32) -> Self {
        let mut entries = Vec::with_capacity(mixer.sources.len() + mixer.subs.len() + 1);
        entries.extend(mixer.sources.iter().enumerate().map(|(index, channel)| {
            MeterChannelBinding {
                kind: MeterChannelKind::Source,
                csd_key: index.to_string(),
                display_name: channel.name.clone(),
                channel_index: Some(index),
            }
        }));
        let mut keys = HashSet::from([MASTER_KEY.to_owned()]);
        // Only the first 40 bytes can survive a suffix, including "_2".
        // These candidates stay occupied for the rest of this compilation.
        let mut next_suffix = HashMap::new();
        for (index, channel) in mixer.subs.iter().enumerate() {
            let base = format!("sub_{}", bus_alias(&channel.name));
            let mut key = truncated(&base, MAX_SUB_KEY_BYTES).to_owned();
            if !keys.insert(key.clone()) {
                let cursor = next_suffix
                    .entry(truncated(&base, MAX_SUB_KEY_BYTES - 2).to_owned())
                    .or_insert(2usize);
                loop {
                    let suffix = format!("_{cursor}");
                    *cursor += 1;
                    key = format!(
                        "{}{suffix}",
                        truncated(&base, MAX_SUB_KEY_BYTES - suffix.len())
                    );
                    if keys.insert(key.clone()) {
                        break;
                    }
                }
            }
            entries.push(MeterChannelBinding {
                kind: MeterChannelKind::Sub,
                csd_key: key,
                display_name: channel.name.clone(),
                channel_index: Some(index),
            });
        }
        entries.push(MeterChannelBinding {
            kind: MeterChannelKind::Master,
            csd_key: MASTER_KEY.to_owned(),
            display_name: "Master".to_owned(),
            channel_index: None,
        });
        Self { entries, nchnls }
    }

    pub(super) fn declare(&self, init: &mut String) {
        for binding in &self.entries {
            for lane in 0..self.nchnls {
                let key = &binding.csd_key;
                writeln!(init, "chn_k\t\"bm_meter_rms_{key}_{lane}\", 2").unwrap();
                writeln!(init, "chn_k\t\"bm_meter_peak_{key}_{lane}\", 2").unwrap();
            }
        }
    }
}

fn truncated(base: &str, max_bytes: usize) -> &str {
    &base[..base.floor_char_boundary(max_bytes)]
}

pub(super) const WINDOW: &str = concat!(
    "kMeterSamples init 0\n",
    "kMeterWindow = sr / 30\n",
    "kMeterSamples += ksmps\n",
    "if kMeterSamples >= kMeterWindow then\n",
    "  kMeterTrig = 1\n",
    "  kMeterBlocks = kMeterSamples / ksmps\n",
    "  kMeterSamples = 0\n",
    "else\n",
    "  kMeterTrig = 0\n",
    "endif\n",
);

pub(super) fn emit_taps(body: &mut String, key: &str, signals: &[String], next_id: &mut usize) {
    for (lane, signal) in signals.iter().enumerate() {
        let id = *next_id;
        *next_id += 1;
        // Square before averaging samples in each block. All blocks carry
        // the same weight, so the root of their mean is the window RMS.
        writeln!(
            body,
            concat!(
                "kMeter_sum_{0} init 0\n",
                "kMeter_power_{0} downsamp {1} * {1}, ksmps\n",
                "kMeter_sum_{0} += kMeter_power_{0}\n",
                "kMeter_peak_{0} maxk {1}, kMeterTrig, 1\n",
                "if kMeterTrig == 1 then\n",
                "  kMeter_rms_{0} = sqrt(kMeter_sum_{0} / kMeterBlocks)\n",
                "  kMeter_sum_{0} = 0\n",
                "  chnset kMeter_rms_{0}, \"bm_meter_rms_{2}_{3}\"\n",
                "  chnset kMeter_peak_{0}, \"bm_meter_peak_{2}_{3}\"\n",
                "endif",
            ),
            id, signal, key, lane,
        )
        .unwrap();
    }
}
