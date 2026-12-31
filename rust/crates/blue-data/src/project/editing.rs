//! Session identities never enter BlueData or XML.
pub(super) mod error;
pub(super) mod identity;
use super::operation::{named, named_patch, named_with_description};
use super::{EditError, LayerKey, ProjectDocument, ProjectEdit, valid_text};
use identity::{AssignmentKey, Kind, NodeId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn document_id(prefix: &str) -> Result<String, EditError> {
    // Also distinguish repeated loads with the same host seed in this runtime.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    // The rustup toolchain used for WebAssembly predates AtomicUsize::try_update.
    #[allow(deprecated)]
    let sequence = NEXT
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
            next.checked_add(1)
        })
        .map_err(|_| EditError::DocumentIdentityExhausted)?;
    Ok(format!("{sequence}:{prefix}"))
}

/// Playable identity of an enabled Orchestra assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrchestraInputTarget {
    Number(u32),
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentTarget {
    pub id: String,
    pub arrangement_id: String,
    pub name: String,
    pub kind: &'static str,
    pub enabled: bool,
    pub text: Option<String>,
    pub comment: Option<String>,
    pub global_orc: Option<String>,
    pub global_sco: Option<String>,
    /// Present only for BlueSynthBuilder, including an empty always-on tab.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub always_on: Option<String>,
    pub udo_code: Option<String>,
}

/// Body-only callers leave the other authored fields untouched.
#[derive(Retained, Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentEdit {
    pub target: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_orc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub global_sco: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub always_on: Option<String>,
}

// serde's derived struct decoder also accepts [target, text]. An edit must
// name both fields so an array can never change a project or cancel a run.
impl<'de> Deserialize<'de> for InstrumentEdit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            target: String,
            text: String,
            comment: Option<String>,
            global_orc: Option<String>,
            global_sco: Option<String>,
            always_on: Option<String>,
        }
        let Fields {
            target,
            text,
            comment,
            global_orc,
            global_sco,
            always_on,
        } = named_with_description(deserializer, "an instrument edit object")?;
        Ok(Self {
            target,
            text,
            comment,
            global_orc,
            global_sco,
            always_on,
        })
    }
}

fn instrument_id(document: &str, key: NodeId) -> String {
    format!("instrument:{document}:{}", key.0)
}

pub(super) fn target_key(document: &str, id: &str) -> Option<NodeId> {
    let (doc, number) = id.rsplit_once(':')?;
    let key: u64 = number.parse().ok()?;
    (doc == document && key.to_string() == number).then_some(NodeId(key))
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ScoreTarget {
    pub id: String,
    pub name: String,
    pub text: String,
}

// Both legacy edit() and revision-bound text patches require named fields.
// An empty object remains a valid no-op.
impl<'de> Deserialize<'de> for ProjectEdit {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            title: Option<String>,
            score_text: Option<String>,
            instrument: Option<InstrumentEdit>,
        }
        let Fields {
            title,
            score_text,
            instrument,
        } = named(d)?;
        Ok(Self {
            title,
            score_text,
            instrument,
        })
    }
}

#[derive(Retained, Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ProjectPatch {
    pub document: String,
    pub revision: u32,
    pub target: Option<String>,
    pub edit: ProjectEdit,
}

named_patch! { ProjectPatch {
    target: Option<String>,
    edit: ProjectEdit,
} }

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextOrigin {
    Command,
    Replay,
    Wire,
}

impl ProjectDocument {
    /// Runtime identity of the successfully loaded document.
    pub fn document_id(&self) -> &str {
        &self.document
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub(super) fn target_id(&self, key: NodeId) -> String {
        format!("{}:{}", self.document, key.0)
    }

    /// Resolve a GenericScore text target to the current placement key.
    pub fn score_placement_key(&self, target: &str) -> Option<super::PlacementKey> {
        let key = target_key(&self.document, target)?;
        let path = self.identities.score_path(key, identity::Kind::Placement)?;
        let project = self.project()?;
        project
            .score
            .has_keyed_phrase(&path)
            .then(|| super::PlacementKey::new(&Arc::from(self.document.as_str()), key))
    }

    /// Resolve an instrument target in the current document.
    pub fn assignment_key(&self, target: &str) -> Option<AssignmentKey> {
        let key = target_key(&self.document, target.strip_prefix("instrument:")?)?;
        self.identities.assignment_slot(key)?;
        Some(AssignmentKey::new(&Arc::from(self.document.as_str()), key))
    }

    /// Resolve a focused authored assignment to its numeric input destination.
    pub fn numeric_input_target(&self, key: &AssignmentKey) -> Option<u32> {
        let target = key.to_opaque_id();
        let node = target_key(&self.document, target.strip_prefix("instrument:")?)?;
        let slot = self.identities.assignment_slot(node)?;
        let assignment = self.project()?.assignment.iter().nth(slot)?;
        assignment.enabled.then(|| assignment.number()).flatten()
    }

    /// Resolve a focused authored assignment to its playable numeric or named target.
    pub fn orchestra_input_target(&self, key: &AssignmentKey) -> Option<OrchestraInputTarget> {
        let target = key.to_opaque_id();
        let node = target_key(&self.document, target.strip_prefix("instrument:")?)?;
        let slot = self.identities.assignment_slot(node)?;
        let assignment = self.project()?.assignment.iter().nth(slot)?;
        if !assignment.enabled
            || (assignment.instrument.blue_x7.is_none() && assignment.instrument.text.is_empty())
        {
            return None;
        }
        if let Some(number) = assignment.number().filter(|&id| id > 0) {
            return Some(OrchestraInputTarget::Number(number));
        }
        let id = assignment.id.as_str();
        (id.starts_with(|c: char| c.is_ascii_alphabetic())
            && id.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()))
        .then(|| OrchestraInputTarget::Named(id.to_owned()))
    }

    pub fn instrument_targets(&self) -> Vec<InstrumentTarget> {
        let Some(project) = &self.current else {
            return vec![];
        };
        project
            .assignment
            .iter()
            .zip(self.identities.assignments())
            .map(|(assignment, &key)| {
                instrument_target(
                    instrument_id(&self.document, key),
                    assignment.id.clone(),
                    assignment.enabled,
                    &assignment.instrument,
                )
            })
            .collect()
    }

    /// Tracks whose instrument is no longer the loaded one, by control owner,
    /// with a mark that differs between one such instrument and the next.
    pub(super) fn replaced_track_instruments(&self) -> HashMap<String, NodeId> {
        let document = Arc::from(self.document.as_str());
        self.identities
            .track_marks()
            .map(|(track, mark)| (LayerKey::new(&document, track).to_opaque_id(), mark))
            .collect()
    }

    /// Differs each time a Track's instrument is replaced or removed, and
    /// returns to what it was on undo. Zero for the loaded instrument.
    pub fn track_instrument_revision(&self, track: &str) -> u64 {
        self.replaced_track_instruments()
            .get(track)
            .map_or(0, |mark| mark.0)
    }

    /// The editable fields of a Track's instrument, which has no arrangement
    /// ID and no enabled switch.
    pub fn track_instrument_target(&self, track: &str) -> Option<InstrumentTarget> {
        if !track.starts_with("layer:") {
            return None;
        }
        let (_, _, voice) = super::instrument::locate_instrument(
            self.current.as_ref()?,
            &self.document,
            &self.identities,
            track,
        )
        .ok()?;
        Some(instrument_target(track.into(), String::new(), true, voice))
    }

    pub fn score_targets(&self) -> Vec<ScoreTarget> {
        let Some(project) = &self.current else {
            return vec![];
        };
        let mut targets = vec![];
        let _: ControlFlow<()> = project.score.visit_keyed_nodes(&self.identities, |node| {
            if let Some((name, text)) = node.node.phrase() {
                targets.push(ScoreTarget {
                    id: self.target_id(node.key),
                    name: name.into(),
                    text: text.into(),
                });
            }
            ControlFlow::Continue(())
        });
        targets
    }

    fn first_score_target(&self) -> Option<String> {
        let project = self.current.as_ref()?;
        match project.score.visit_keyed_nodes(&self.identities, |node| {
            if node.node.phrase().is_some() {
                ControlFlow::Break(node.key)
            } else {
                ControlFlow::Continue(())
            }
        }) {
            ControlFlow::Break(key) => Some(self.target_id(key)),
            ControlFlow::Continue(()) => None,
        }
    }

    /// Capture the base revision when opening a draft.
    pub fn patch(&self, target: Option<String>, edit: ProjectEdit) -> ProjectPatch {
        ProjectPatch {
            document: self.document.clone(),
            revision: self.revision,
            target,
            edit,
        }
    }

    /// Compatibility operation for the first GenericScore.
    pub fn edit(&mut self, edit: ProjectEdit) -> Result<ProjectEdit, EditError> {
        let target = edit
            .score_text
            .as_ref()
            .and_then(|_| self.first_score_target());
        self.apply_patch(self.patch(target, edit))
            .map(|inverse| inverse.edit)
    }

    pub(super) fn swap_text(
        &mut self,
        target: Option<&str>,
        edit: &mut ProjectEdit,
        origin: TextOrigin,
    ) -> Result<Option<super::ChangeKind>, EditError> {
        if edit.title.as_deref().is_some_and(|s| !valid_text(s))
            || edit.score_text.as_deref().is_some_and(|s| !valid_text(s))
            || edit.instrument.as_ref().is_some_and(|e| {
                [
                    Some(&e.text),
                    e.comment.as_ref(),
                    e.global_orc.as_ref(),
                    e.global_sco.as_ref(),
                    e.always_on.as_ref(),
                ]
                .into_iter()
                .flatten()
                .any(|text| !valid_text(text))
            })
        {
            return Err(EditError::InvalidProjectText);
        }
        let project = self.current.as_mut().ok_or(EditError::NoProject)?;
        let instrument = if let Some(change) = &mut edit.instrument {
            let (_, site, voice) = super::instrument::locate_instrument(
                project,
                &self.document,
                &self.identities,
                &change.target,
            )
            .map_err(|error| match error {
                EditError::InvalidInstrumentTarget => error,
                _ => EditError::MissingInstrumentTarget,
            })?;
            if origin != TextOrigin::Replay
                && let Some(index) = site.assignment()
                && let Some(text) = &change.always_on
            {
                super::instrument::editing::check_always_on(
                    project,
                    index,
                    text,
                    origin == TextOrigin::Wire,
                )?;
            }
            let editable = voice.has_widgets()
                || (voice.supports_code_editing() && change.always_on.is_none())
                || (voice.blue_x7.is_some()
                    && change.always_on.is_none()
                    && change.global_orc.is_none()
                    && change.global_sco.is_none());
            if !editable {
                return Err(EditError::MissingInstrumentTarget);
            }
            Some((site, change))
        } else {
            None
        };
        let score = if let Some(id) = target {
            let key = target_key(&self.document, id).ok_or(EditError::InvalidScoreTarget)?;
            let path = self
                .identities
                .score_path(key, Kind::Placement)
                .ok_or(EditError::MissingScoreTarget)?;
            let text = project
                .score
                .keyed_phrase_mut(&path)
                .ok_or(EditError::MissingScoreTarget)?;

            edit.score_text.as_mut().map(|value| (text, value))
        } else if edit.score_text.is_some() {
            return Err(EditError::MissingScoreTarget);
        } else {
            None
        };
        fn swap((current, proposed): (&mut String, &mut String)) -> bool {
            if current == proposed {
                return false;
            }
            std::mem::swap(current, proposed);
            true
        }
        let title = edit
            .title
            .as_mut()
            .is_some_and(|value| swap((&mut project.properties.title, value)));
        let score = score.is_some_and(swap);
        let instrument = instrument.is_some_and(|(site, edit)| {
            let voice = site
                .instrument_mut(project)
                .expect("located above and unchanged since");
            if let Some(voice) = &mut voice.blue_x7 {
                let code = swap((&mut voice.post, &mut edit.text));
                let comment = edit
                    .comment
                    .as_mut()
                    .is_some_and(|value| swap((&mut voice.comment, value)));
                return code || comment;
            }
            let mut changed = swap((&mut voice.text, &mut edit.text));
            for (current, value) in [
                (&mut voice.comment, &mut edit.comment),
                (&mut voice.global_orc, &mut edit.global_orc),
                (&mut voice.global_sco, &mut edit.global_sco),
                (&mut voice.always_on, &mut edit.always_on),
            ] {
                if let Some(proposed) = value {
                    changed |= swap((current, proposed));
                }
            }
            changed
        });
        Ok(
            (title || score || instrument).then_some(super::ChangeKind::Text {
                title,
                score,
                instrument,
            }),
        )
    }
}

fn instrument_target(
    id: String,
    arrangement_id: String,
    enabled: bool,
    voice: &super::instrument::GenericInstrument,
) -> InstrumentTarget {
    let editable = voice.supports_code_editing();
    let blue_x7 = voice.blue_x7.as_deref();
    InstrumentTarget {
        id,
        arrangement_id,
        name: voice.name.clone(),
        kind: voice.kind,
        enabled,
        text: blue_x7
            .map(|voice| voice.post.clone())
            .or_else(|| editable.then(|| voice.text.clone())),
        comment: blue_x7
            .map(|voice| voice.comment.clone())
            .or_else(|| editable.then(|| voice.comment.clone())),
        global_orc: editable.then(|| voice.global_orc.clone()),
        global_sco: editable.then(|| voice.global_sco.clone()),
        always_on: voice.has_widgets().then(|| voice.always_on.clone()),
        udo_code: editable.then(|| voice.opcodes.render()),
    }
}
