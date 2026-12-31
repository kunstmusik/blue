//! Restrict prepared media to audio-only Tracks and bounded clip inventory.
use super::{Group, Score};
use crate::project::{CompileError, audio_clip::AudioClip, editing::identity::IdentityIndex};

const PATH: &str = "/blueData/score/trackLayerGroup/tracks/track";
const MAX_CLIPS: usize = 64;
const MAX_TRACKS: usize = 64;

pub(in crate::project) struct ScheduledTrack<'a> {
    pub id: &'a str,
    pub key: u32,
    pub clips: Vec<(u64, &'a AudioClip)>,
}

impl Score {
    pub(in crate::project) fn scheduled_tracks(
        &self,
        identities: &IdentityIndex,
        mixer_enabled: bool,
    ) -> Result<Vec<ScheduledTrack<'_>>, CompileError> {
        let shape = || {
            CompileError::new(
                PATH,
                "Prepared Track Score requires audio-only Tracks with 1–64 clips.",
            )
        };
        if self.groups.is_empty()
            || !self
                .groups
                .iter()
                .all(|group| matches!(group, Group::Tracks { .. }))
        {
            return Err(shape());
        }
        if !self.chain.0.is_empty() {
            return Err(CompileError::new(
                PATH,
                "Prepared Track Score requires enabled Tracks without note processors, instruments or automation.",
            ));
        }
        let mut tracks = Vec::new();
        let mut total_clips = 0usize;
        let groups: Vec<_> = self.keyed_groups(identities).collect();
        if groups.len() != self.groups.len() {
            return Err(shape());
        }
        for (group, group_node) in self.groups.iter().zip(groups) {
            let Group::Tracks { layers, .. } = group else {
                unreachable!("checked above");
            };
            let nodes: Vec<_> = group_node.children().collect();
            if nodes.len() != layers.len() {
                return Err(shape());
            }
            for (track, node) in layers.iter().zip(nodes) {
                if !track.objects.is_empty()
                    || track.instrument.is_some()
                    || !track.chain.0.is_empty()
                    || !track.automation_ids.is_empty()
                    || (!self.track_flags_use_mixer(mixer_enabled)
                        && (track.solo || (!track.audio.is_empty() && track.muted)))
                {
                    return Err(CompileError::new(
                        PATH,
                        "Prepared Track Score requires an enabled Track without note processors, instruments or automation.",
                    ));
                }
                if track.audio.is_empty() {
                    continue;
                }
                total_clips = total_clips
                    .checked_add(track.audio.len())
                    .filter(|&count| count <= MAX_CLIPS)
                    .ok_or_else(shape)?;
                if tracks.len() >= MAX_TRACKS {
                    return Err(shape());
                }
                let id = track.id.as_deref().ok_or_else(shape)?;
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
                tracks.push(ScheduledTrack { id, key, clips });
            }
        }
        if tracks.is_empty() {
            return Err(shape());
        }
        Ok(tracks)
    }
}

impl Score {
    /// The launcher does not provide a Score participant in a media pass.
    pub(in crate::project) fn empty_audio_bin_tracks(&self) -> bool {
        self.chain.0.is_empty()
            && self.groups.iter().all(|group| {
                matches!(group,Group::Tracks{layers,..} if layers.iter().all(|t|
              t.objects.is_empty() && t.audio.is_empty() && t.instrument.is_none() &&
              t.chain.0.is_empty() && t.automation_ids.is_empty() && !t.muted && !t.solo))
            })
    }
}
