//! Prepare an isolated disk render and exchange a leaf placement with its
//! FrozenSoundObject wrapper. The host owns the WAV and its publication.
use super::{
    Content, Coordinate, Group, Object, Score, SoundLayer, TimeBehavior,
    library::edit::validate_placement_references,
};
use crate::project::{
    ChangeKind, EditError, HistoryState, ProjectDocument, ProjectOperation,
    editing::{document_id, identity::Kind, target_key},
    properties::channel_count,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreezeMode {
    Freeze,
    Unfreeze,
}

#[derive(Clone, Debug)]
pub struct FreezePatch {
    pub(in crate::project) document: String,
    pub(in crate::project) revision: u32,
    pub(in crate::project) history_state: HistoryState,
    pub(in crate::project) target: String,
    pub(in crate::project) replacement: FreezeReplacement,
}

impl FreezePatch {
    pub fn label(&self) -> &'static str {
        match self.replacement {
            FreezeReplacement::RestoreOriginal => "Unfreeze SoundObject",
            FreezeReplacement::Exact(_) => "Freeze SoundObject",
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::project) enum FreezeReplacement {
    RestoreOriginal,
    Exact(Arc<Object>),
}

fn supported_source(source: &Object) -> bool {
    // These sources have no active descendant IDs to detach. Instances
    // retain their project library references inside the frozen original.
    matches!(
        source.content,
        Content::Generic(_) | Content::Pattern(_) | Content::Instance(_)
    )
}

impl ProjectDocument {
    fn freeze_path(&self, target: &str) -> Result<[usize; 3], EditError> {
        let opaque = target.strip_prefix("placement:").unwrap_or(target);
        let key = target_key(&self.document, opaque).ok_or(EditError::InvalidScoreTarget)?;
        let path = self
            .identities
            .score_path(key, Kind::Placement)
            .ok_or(EditError::MissingScoreTarget)?;
        path.try_into().map_err(|_| EditError::FreezePlacement)
    }

    pub fn freeze_mode(&self, target: &str) -> Result<FreezeMode, EditError> {
        let path = self.freeze_path(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        if !matches!(project.score.groups.get(path[0]), Some(Group::Poly(_))) {
            return Err(EditError::FreezePlacement);
        }
        let object = project
            .score
            .placed_object(&path)
            .ok_or(EditError::MissingScoreTarget)?;
        match &object.content {
            Content::Frozen { original, .. } => original
                .as_deref()
                .filter(|source| supported_source(source))
                .map(|_| FreezeMode::Unfreeze)
                .ok_or(EditError::FreezeOriginal),
            _ if supported_source(object) => Ok(FreezeMode::Freeze),
            _ => Err(EditError::FreezePlacement),
        }
    }

    /// The host compiles this snapshot and supplies metadata from its verified
    /// wave. The live project and its history are independent.
    pub fn into_freeze_render_snapshot(mut self, target: &str) -> Result<Self, EditError> {
        let (path, start, end) = self.freeze_range(target)?;
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let source = project.score.placed_object(&path).unwrap().clone();
        let mut group = Score::authored_poly_group();
        let Group::Poly(root) = &mut group else {
            unreachable!("authored sound-object group");
        };
        let Content::Poly(poly) = &mut root.content else {
            unreachable!("authored sound-object group layers");
        };
        let mut layer = SoundLayer::authored(None, 0);
        layer.objects.push(source);
        poly.layers = vec![layer];
        project.score.groups = vec![group];
        project.render_start = start;
        project.render_end = end;
        project.properties.disk_entire = false;
        self.identities = crate::project::editing::identity::IdentityIndex::build(project)?;
        // Rebuilding the shortened timeline can reuse a key from a different
        // live placement. Give the detached document independent edit authority.
        self.document = document_id("freeze-render")?;
        self.revision = 0;
        self.history_state = Default::default();
        self.next_redo = None;
        Ok(self)
    }

    fn freeze_range(&self, target: &str) -> Result<([usize; 3], f64, f64), EditError> {
        if self.load_failed || self.freeze_mode(target)? != FreezeMode::Freeze {
            return Err(EditError::FreezePlacement);
        }
        let path = self.freeze_path(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        let score = &project.score;
        let Group::Poly(root) = &score.groups[path[0]] else {
            return Err(EditError::FreezePlacement);
        };
        let Content::Poly(poly) = &root.content else {
            return Err(EditError::FreezePlacement);
        };
        let layer = &poly.layers[path[1]];
        if project.mixer.enabled
            || !project.global_sco.trim().is_empty()
            || project.assignment.iter().any(|assignment| {
                assignment.enabled
                    && (!assignment.instrument.always_on.trim().is_empty()
                        || !assignment.instrument.global_sco.trim().is_empty())
            })
            || !score.chain.0.is_empty()
            || !root.basic.chain.0.is_empty()
            || !layer.chain.0.is_empty()
            || root.basic.start.beats != 0.
            || root.basic.behavior != TimeBehavior::None
        {
            return Err(EditError::FreezeRenderContext);
        }
        let disk = channel_count(&project.properties.disk_channels);
        let realtime = channel_count(&project.properties.channels);
        if !matches!((disk, realtime), (Some(disk @ (1 | 2)), Some(realtime)) if disk <= realtime) {
            return Err(EditError::FreezeChannels);
        }
        let object = &layer.objects[path[2]];
        let start = object.basic.start.beats;
        let end = start + object.basic.duration.beats;
        if start < 0. || !end.is_finite() || end <= start {
            return Err(EditError::FreezeDuration);
        }
        Ok((path, start, end))
    }

    pub fn freeze_operation(
        &self,
        target: String,
        file: String,
        channels: u32,
        seconds: f64,
    ) -> Result<ProjectOperation, EditError> {
        self.checked_revision(&self.document, Some(self.revision))?;
        let (path, start, _) = self.freeze_range(&target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        let score = &project.score;
        let source = score
            .placed_object(&path)
            .ok_or(EditError::MissingScoreTarget)?;
        let basename = file
            .strip_prefix("freeze")
            .and_then(|name| name.strip_suffix(".wav"));
        if !basename.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            || !matches!(channels, 1 | 2)
        {
            return Err(EditError::FreezeMedia);
        }
        if Some(channels) != channel_count(&project.properties.disk_channels) {
            return Err(EditError::FreezeChannels);
        }
        if project.stored_audio_paths().iter().any(|path| {
            path.rsplit(['/', '\\']).next().is_some_and(|name| {
                name.trim_end_matches([' ', '.'])
                    .eq_ignore_ascii_case(&file)
            })
        }) {
            return Err(EditError::FreezeMediaReserved);
        }
        let tempo = &score.time_context().tempo;
        let duration = tempo.seconds_to_beats(tempo.beats_to_seconds(start) + seconds) - start;
        if !seconds.is_finite() || seconds <= 0. || !duration.is_finite() || duration <= 0. {
            return Err(EditError::FreezeDuration);
        }
        let mut basic = source.basic.clone();
        basic.name = format!("F: {}", basic.name);
        basic.duration = Coordinate::beats(duration);
        basic.repeat = None;
        basic.behavior = TimeBehavior::None;
        basic.chain = Default::default();
        let object = Object {
            basic,
            content: Content::Frozen {
                channels: Some(i64::from(channels)),
                file,
                original: Some(Box::new(source.clone())),
            },
        };
        validate_placement_references(score, &path[..2], &object)?;
        Ok(self.freeze_patch(target, FreezeReplacement::Exact(Arc::new(object))))
    }

    pub fn unfreeze_operation(&self, target: String) -> ProjectOperation {
        self.freeze_patch(target, FreezeReplacement::RestoreOriginal)
    }

    fn freeze_patch(&self, target: String, replacement: FreezeReplacement) -> ProjectOperation {
        ProjectOperation::Freeze(FreezePatch {
            document: self.document.clone(),
            revision: self.revision,
            history_state: self.history_state(),
            target,
            replacement,
        })
    }

    pub(in crate::project) fn swap_freeze(
        &mut self,
        target: &str,
        replacement: &mut FreezeReplacement,
    ) -> Result<Option<ChangeKind>, EditError> {
        let path = self.freeze_path(target)?;
        let project = self.project().ok_or(EditError::NoProject)?;
        let score = &project.score;
        let source = score
            .placed_object(&path)
            .ok_or(EditError::MissingScoreTarget)?;
        let next = match replacement {
            FreezeReplacement::RestoreOriginal => {
                if self.freeze_mode(target)? != FreezeMode::Unfreeze {
                    return Err(EditError::FreezeOriginal);
                }
                let Content::Frozen {
                    original: Some(original),
                    ..
                } = &source.content
                else {
                    return Err(EditError::FreezeOriginal);
                };
                let mut original = original.as_ref().clone();
                original.basic.start = source.basic.start;
                original
            }
            FreezeReplacement::Exact(object) => object.as_ref().clone(),
        };
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let layer = project.score.sound_layer_mut(&path[..2])?;
        let previous = std::mem::replace(&mut layer.objects[path[2]], next);
        let text_target = (matches!(previous.content, Content::Generic(_))
            || matches!(layer.objects[path[2]].content, Content::Generic(_)))
        .then(|| {
            target
                .strip_prefix("placement:")
                .unwrap_or(target)
                .to_owned()
        });
        *replacement = FreezeReplacement::Exact(Arc::new(previous));
        self.identities.debug_validate(project);
        Ok(Some(ChangeKind::Freeze { text_target }))
    }
}
