//! Ordinary stereo Score panners. These are compiler-owned settings, not
//! authorable automation parameters. Keep them out of the wire inventory.
use super::{
    EngineLiveState, EngineManualValue, EnginePlan, LiveControlError, Mixer, ProjectDocument,
};
use crate::project::{csd::PannerBindings, mixer::PAN_LAWS_DB};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Setting {
    Law,
    Boost,
    Mode(String),
}

impl Setting {
    fn owner(&self) -> &str {
        match self {
            Self::Mode(id) => id,
            Self::Law | Self::Boost => "mixer",
        }
    }

    fn domain(&self) -> &'static [f64] {
        match self {
            Self::Law => &PAN_LAWS_DB,
            Self::Boost => &[0., 1.],
            Self::Mode(_) => &[0., 1., 2.],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(in crate::project::engine_plan) struct Catalog(BTreeMap<Setting, (String, f64)>);

#[derive(Clone, Debug)]
pub(super) struct Settings {
    values: BTreeMap<Setting, f64>,
    ordinary: Option<Arc<Catalog>>,
}

impl Settings {
    pub(super) fn new(doc: &ProjectDocument, mixer: &Mixer) -> Self {
        let mut values = BTreeMap::from([
            (Setting::Law, mixer.law),
            (Setting::Boost, if mixer.boost { 1. } else { 0. }),
        ]);
        for (slot, channel) in mixer.channels() {
            let key = doc.mixer_channel_id(doc.identities.mixer_channel_key(slot));
            let mode = match channel.mode.as_str() {
                "dualPan" => 2.,
                "stereoPan" => 1.,
                _ => 0.,
            };
            values.insert(Setting::Mode(key), mode);
        }
        Self {
            values,
            ordinary: None,
        }
    }

    pub(super) fn changes(
        &self,
        state: &EngineLiveState,
        generation: &Arc<()>,
        writes: &mut Vec<EngineManualValue>,
        deferred: &mut Option<LiveControlError>,
    ) {
        let after = &state.pan;
        for (key, value) in &after.values {
            // Adding a strip is its own structural edit. Even with the same
            // name or slot it must never take a removed strip's writer.
            if self.values.get(key).is_none_or(|old| old == value) {
                continue;
            }
            let Some((channel, _)) = after.ordinary.as_ref().and_then(|p| p.0.get(key)) else {
                // A newly admitted Subchannel has a native Balance lane.
                // Returning to that mode reuses the acknowledged route,
                // without sending a mode change to a compiled strip.
                if !matches!(key, Setting::Mode(id) if *value == 0. && state.routed_pans.contains_key(id))
                {
                    *deferred = Some(LiveControlError::Unsupported);
                }
                continue;
            };
            writes.push(EngineManualValue {
                owner: key.owner().to_owned(),
                parameter_id: channel.clone(),
                channel: channel.clone(),
                value: *value,
                // A rejected setting may be an attenuation. Gate openings
                // must wait for the confirmed setting, just as for levels.
                level: true,
                machine: None,
                generation: generation.clone(),
            });
        }
    }
}

impl Catalog {
    pub(in crate::project::engine_plan) fn bind(
        doc: &ProjectDocument,
        mixer: &Mixer,
        compiled: Option<&PannerBindings>,
    ) -> Self {
        let Some(compiled) = compiled else {
            return Self::default();
        };
        let settings = Settings::new(doc, mixer).values;
        let mut channels = BTreeMap::new();
        let modes: HashMap<_, _> = compiled
            .channels
            .iter()
            .map(|p| (p.channel_identity.as_str(), &p.mode_channel))
            .collect();
        for (slot, channel) in mixer.channels() {
            let key = Setting::Mode(doc.mixer_channel_id(doc.identities.mixer_channel_key(slot)));
            if let Some(&symbol) = modes.get(channel.ids[0].as_str()) {
                let seed = settings[&key];
                channels.insert(key, (symbol.clone(), seed));
            }
        }
        for (key, symbol) in [
            (Setting::Law, compiled.score_law_channel),
            (Setting::Boost, compiled.score_boost_channel),
        ] {
            let seed = settings[&key];
            channels.insert(key, (symbol.to_owned(), seed));
        }
        Self(channels)
    }

    pub(super) fn restage(
        &mut self,
        generation: &Arc<()>,
        confirmed: &HashMap<&str, &EngineManualValue>,
        replacements: &mut HashMap<String, String>,
    ) -> Result<usize, LiveControlError> {
        let mut used = 0;
        for (setting, (channel, seed)) in &mut self.0 {
            let Some(write) = confirmed.get(channel.as_str()) else {
                continue;
            };
            if !Arc::ptr_eq(generation, &write.generation)
                || setting.owner() != write.owner
                || write.parameter_id != *channel
                || !setting.domain().contains(&write.value)
            {
                return Err(LiveControlError::BindingChanged);
            }
            super::add_initializer(replacements, channel, *seed, write.value);
            *seed = write.value;
            used += 1;
        }
        Ok(used)
    }
}

impl EnginePlan {
    /// Manual channels for ordinary Scores and their qualified insert and
    /// routing companions. Shared schedules require separate admission.
    pub fn ordinary_pan_channels(&self) -> impl Iterator<Item = (&str, f64)> {
        self.panners
            .0
            .values()
            .map(|(name, value)| (name.as_str(), *value))
    }

    /// Discrete legal settings for manual-only host writes. Bound at
    /// startup alongside the seeds, without classifying arbitrary names.
    pub fn ordinary_pan_domains(&self) -> impl Iterator<Item = (&str, &'static [f64])> {
        self.panners
            .0
            .iter()
            .map(|(setting, (name, _))| (name.as_str(), setting.domain()))
    }

    /// Project against an ordinary Score started with the panner catalog.
    pub fn ordinary_running_state(
        &self,
        document: &ProjectDocument,
    ) -> Result<EngineLiveState, LiveControlError> {
        let mut state = self.running_state(document)?;
        self.bind_ordinary_panners(&mut state);
        Ok(state)
    }

    pub(in crate::project) fn bind_ordinary_panners(&self, state: &mut EngineLiveState) {
        state.pan.ordinary = Some(self.panners.clone());
    }
}
