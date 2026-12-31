//! Move one existing clip between root Tracks, keeping its placement identity.
use super::super::{Group, Score, SoundLayer};
use crate::project::{
    ChangeKind, EditError, ProjectDocument,
    audio_clip::{AudioClipAction, AudioClipEdit},
    editing::{
        identity::{Kind, NodeId},
        target_key,
    },
};

impl ProjectDocument {
    pub(super) fn audio_clip_destination(
        &self,
        target: &str,
    ) -> Result<(NodeId, [usize; 2]), EditError> {
        let key = target
            .strip_prefix("layer:")
            .and_then(|id| target_key(&self.document, id))
            .ok_or(EditError::InvalidLayerTarget)?;
        Ok((key, self.audio_clip_track(key)?))
    }

    fn audio_clip_track(&self, key: NodeId) -> Result<[usize; 2], EditError> {
        let path = self
            .identities
            .score_path(key, Kind::Layer)
            .ok_or(EditError::MissingLayerTarget)?;
        let score = &self.project().ok_or(EditError::NoProject)?.score;
        let [group, layer] = path.as_slice() else {
            return Err(EditError::InvalidLayerTarget);
        };
        root_track(score, [*group, *layer]).ok_or(EditError::InvalidLayerTarget)?;
        Ok([*group, *layer])
    }

    pub(super) fn relocate_audio_clip(
        &mut self,
        target: &str,
        action: &mut AudioClipAction,
    ) -> Result<Option<ChangeKind>, EditError> {
        let (key, path) = self.placed_clip_address(target)?;
        let [group, layer, child] = path.as_slice() else {
            return Err(EditError::InvalidClipTarget);
        };
        let source_path = [*group, *layer];
        let project = self.project().ok_or(EditError::NoProject)?;
        let score = &project.score;
        let source = root_track(score, source_path).ok_or(EditError::InvalidClipTarget)?;
        let source_index = child
            .checked_sub(source.objects.len())
            .ok_or(EditError::InvalidClipTarget)?;
        let (source_boundary, clip) = source
            .audio
            .get(source_index)
            .ok_or(EditError::MissingClipTarget)?;
        let (source_start, duration) = clip.authored_placement();
        let source_track = self.identities.children(self.identities.groups()[*group])[*layer];

        let (destination, destination_path, audio_index, before_objects, start) = match action {
            AudioClipAction::Edit(edit @ AudioClipEdit::MoveToTrack { .. }) => {
                let AudioClipEdit::MoveToTrack { layer, .. } = edit else {
                    unreachable!()
                };
                let (destination, destination_path) = self.audio_clip_destination(layer)?;
                let playback = project.track_audio_clock();
                if destination == source_track {
                    let score = &mut self.current.as_mut().ok_or(EditError::NoProject)?.score;
                    let clock = score.context.clone();
                    let clip = score
                        .placed_clip_mut(&path)
                        .ok_or(EditError::MissingClipTarget)?;
                    return action.swap(clip, &clock, playback.as_ref());
                }
                let track =
                    root_track(score, destination_path).expect("validated destination Track");
                let candidate = clip.edited(edit, score.time_context(), playback.as_ref())?;
                (
                    destination,
                    destination_path,
                    track.audio.len(),
                    track.objects.len(),
                    candidate.authored_placement().0,
                )
            }
            AudioClipAction::Relocate {
                track,
                audio_index,
                before_objects,
                start,
            } => (
                *track,
                self.audio_clip_track(*track)?,
                *audio_index,
                *before_objects,
                *start,
            ),
            _ => unreachable!("clip relocation has its own history path"),
        };

        let source_boundary = *source_boundary;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let (_, mut clip) = project
            .score
            .sound_layer_mut(&source_path)
            .expect("validated source Track")
            .audio
            .remove(source_index);
        let keys = self.identities.remove(key).expect("validated clip key");
        clip.set_placement(start, duration);
        let track = project
            .score
            .sound_layer_mut(&destination_path)
            .expect("validated destination Track");
        // The audio vector carries authored order, while identity children list
        // every sound object first. Restore both coordinates when replaying.
        track.audio.insert(audio_index, (before_objects, clip));
        self.identities
            .insert(Some(destination), track.objects.len() + audio_index, keys);
        self.identities.debug_validate(project);
        *action = AudioClipAction::Relocate {
            track: source_track,
            audio_index: source_index,
            before_objects: source_boundary,
            start: source_start,
        };
        Ok(Some(ChangeKind::AudioClip))
    }
}

fn root_track(score: &Score, [group, layer]: [usize; 2]) -> Option<&SoundLayer> {
    let Group::Tracks { layers, .. } = score.groups.get(group)? else {
        return None;
    };
    layers.get(layer)
}
