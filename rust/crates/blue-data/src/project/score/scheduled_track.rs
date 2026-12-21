//! Restrict prepared media to one audio-only Track and bounded clip inventory.
use super::{Group, Score};
use crate::project::{CompileError, audio_clip::AudioClip, editing::identity::IdentityIndex};

const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track";
const MAX_CLIPS: usize = 64;

pub(in crate::project) struct ScheduledTrack<'a> {
    pub id: &'a str,
    pub key: u32,
    pub clips: Vec<(u64, &'a AudioClip)>,
}

impl Score {
    pub(in crate::project) fn scheduled_track(
        &self,
        identities: &IdentityIndex,
        mixer_enabled: bool,
    ) -> Result<ScheduledTrack<'_>, CompileError> {
        let shape = || {
            CompileError::new(
                PATH,
                "Prepared Track Score requires one audio-only Track with 1–64 clips.",
            )
        };
        let [Group::Tracks { layers, .. }] = self.groups.as_slice() else {
            return Err(shape());
        };
        let [track] = layers.as_slice() else {
            return Err(shape());
        };
        if !(1..=MAX_CLIPS).contains(&track.audio.len()) {
            return Err(shape());
        }
        if !track.objects.is_empty()
            || track.instrument.is_some()
            || !self.chain.0.is_empty()
            || !track.chain.0.is_empty()
            || !track.automation_ids.is_empty()
            || (track.muted && !self.track_flags_use_mixer(mixer_enabled))
        {
            return Err(CompileError::new(
                PATH,
                "Prepared Track Score requires an enabled Track without note processors, instruments or automation.",
            ));
        }
        let id = track.id.as_deref().ok_or_else(shape)?;
        let node = self
            .keyed_groups(identities)
            .next()
            .and_then(|group| group.children().next())
            .ok_or_else(shape)?;
        let key = u32::try_from(node.key.scheduled_event_id()).map_err(|_| {
            CompileError::new(
                PATH,
                "Prepared Track Score exceeds the available Track identities.",
            )
        })?;
        let clips: Vec<_> = node
            .children()
            .zip(&track.audio)
            .map(|(node, (_, clip))| (node.key.scheduled_event_id(), clip))
            .collect();
        if clips.len() != track.audio.len() {
            return Err(shape());
        }
        Ok(ScheduledTrack { id, key, clips })
    }
}
