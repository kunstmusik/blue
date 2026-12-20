//! Isolate selected authored placements without generating any unselected
//! content. This detached document is owned by the audition playback pass.
use super::{Content, Coordinate, Group, Object, SoundLayer, TimeBehavior};
use crate::project::{
    ProjectDocument,
    editing::{
        document_id,
        identity::{IdentityIndex, Kind},
        target_key,
    },
};
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
struct Selection {
    whole: bool,
    children: BTreeMap<usize, Self>,
}

impl Selection {
    fn insert(&mut self, path: &[usize]) {
        match path.split_first() {
            Some((&slot, rest)) => self.children.entry(slot).or_default().insert(rest),
            None => self.whole = true,
        }
    }

    fn child(&self, slot: usize) -> Option<&Self> {
        if self.whole {
            Some(self)
        } else {
            self.children.get(&slot)
        }
    }
}

#[derive(Clone, Copy)]
struct Span {
    start: f64,
    end: f64,
}

impl Span {
    fn add(range: &mut Option<Self>, next: Self) {
        *range = Some(match *range {
            Some(before) => Self {
                start: before.start.min(next.start),
                end: before.end.max(next.end),
            },
            None => next,
        });
    }
}

impl ProjectDocument {
    /// Consume a disposable copy of the current project for selected-object
    /// audition. New document authority prevents any captured editor key from
    /// being applied to this shortened timeline.
    pub fn into_audition_snapshot(mut self, targets: &[String]) -> Result<Self, String> {
        if targets.is_empty() {
            return Err("Audition requires a selected Score Object.".into());
        }
        self.compilable().map_err(|error| error.to_string())?;
        let mut selected = Selection::default();
        let mut seen = HashSet::new();
        for target in targets {
            let (opaque, kind) = if let Some(group) = target.strip_prefix("group:") {
                (group, Kind::Group)
            } else if target.starts_with("clip:") {
                return Err("Audition of AudioClips is unavailable.".into());
            } else {
                (
                    target.strip_prefix("placement:").unwrap_or(target),
                    Kind::Placement,
                )
            };
            let key = target_key(&self.document, opaque)
                .ok_or("A selected Score Object belongs to a different document.")?;
            if !seen.insert(key) {
                return Err("Audition selection contains a duplicate Score Object.".into());
            }
            let path = self
                .identities
                .score_path(key, kind)
                .ok_or("A selected Score Object is no longer available.")?;
            selected.insert(&path);
        }

        let project = self.current.as_mut().ok_or("No project is loaded.")?;
        let mut range = None;
        for (slot, mut group) in std::mem::take(&mut project.score.groups)
            .into_iter()
            .enumerate()
        {
            let Some(selection) = selected.child(slot) else {
                continue;
            };
            let span = match &mut group {
                Group::Poly(root) => {
                    if root.basic.start.beats != 0. {
                        return Err(
                            "Audition of an offset top-level PolyObject is unavailable.".into()
                        );
                    }
                    retain_object(root, selection, 0., true)?
                }
                Group::Tracks { layers, .. } if !selection.whole => {
                    retain_layers(layers, selection, 0.)?
                }
                Group::Tracks { .. } => {
                    return Err(
                        "Select individual SoundObjects within the Track group to audition them."
                            .into(),
                    );
                }
                Group::Patterns(_) => {
                    return Err("Audition of Pattern layer sources is unavailable.".into());
                }
            };
            if let Some(span) = span {
                Span::add(&mut range, span);
            }
            project.score.groups.push(group);
        }

        let range = range.ok_or("Selected Score Objects have no playable render range.")?;
        if range.start < 0. || range.end <= range.start {
            return Err("Selected Score Objects have no playable render range.".into());
        }
        // Electron clears only the retained Score layers. Keep Master,
        // submix, source and shared definition gates exactly as authored.
        project.clips = None;
        project.render_start = range.start;
        project.render_end = range.end
            + if project.mixer.enabled {
                project.mixer.extra
            } else {
                0.
            };
        if !project.render_end.is_finite() {
            return Err("Audition range with mixer tail is too long.".into());
        }
        project.loop_rendering = false;
        project.properties.disk_entire = false;
        self.identities = IdentityIndex::build(project).map_err(|error| error.to_string())?;
        self.document = document_id("score-audition").map_err(|error| error.to_string())?;
        self.revision = 0;
        self.history_state = Default::default();
        self.next_redo = None;
        Ok(self)
    }
}

fn retain_layers(
    layers: &mut Vec<SoundLayer>,
    selection: &Selection,
    origin: f64,
) -> Result<Option<Span>, String> {
    let mut range = None;
    for (slot, mut layer) in std::mem::take(layers).into_iter().enumerate() {
        let Some(pick) = selection.child(slot) else {
            continue;
        };
        layer.muted = false;
        layer.solo = false;
        layer.audio.clear();
        for (slot, mut object) in std::mem::take(&mut layer.objects).into_iter().enumerate() {
            let Some(pick) = pick.child(slot) else {
                continue;
            };
            if let Some(span) = retain_object(&mut object, pick, origin, false)? {
                Span::add(&mut range, span);
            }
            layer.objects.push(object);
        }
        layers.push(layer);
    }
    Ok(range)
}

fn retain_object(
    object: &mut Object,
    selection: &Selection,
    origin: f64,
    root: bool,
) -> Result<Option<Span>, String> {
    let start = origin + object.basic.start.beats;
    let end = start + object.basic.duration.beats;
    if !start.is_finite() || !end.is_finite() {
        return Err("Selected Score Objects do not have a finite render range.".into());
    }
    let mut span = None;
    if let Content::Poly(poly) = &mut object.content {
        // Removing children changes the source span for these transforms.
        // Keep this change on the time-preserving path until the compiler can
        // preserve the original span and all repeated occurrence boundaries.
        if object.basic.behavior != TimeBehavior::None {
            return Err("Audition through scaled or repeated PolyObjects is unavailable.".into());
        }
        span = retain_layers(&mut poly.layers, selection, start)?;
        if !root
            && let Some(children) = span
            && children.end > end
        {
            // The renderer gates the parent before reaching its children.
            // The detached unscaled parent must include an authored overhang.
            object.basic.duration = Coordinate::beats(children.end - start);
        }
    } else if matches!(object.content, Content::Comment(_)) {
        return Ok(None);
    } else if matches!(object.content, Content::Zak { .. }) {
        return Err("Audition of ZakLineObject is unavailable.".into());
    }
    if selection.whole && !root && end > start {
        Span::add(&mut span, Span { start, end });
    }
    Ok(span)
}
