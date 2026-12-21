//! Isolate selected Score placements in a detached playback document.
//! The project orchestra, global score and mixer remain the playback context.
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
    /// being applied to this shortened timeline. A Track AudioClip is
    /// previewed individually using its ordinary playback voice.
    pub fn into_audition_snapshot(mut self, targets: &[String]) -> Result<Self, String> {
        if targets.is_empty() {
            return Err("Audition requires a selected Score Object.".into());
        }
        self.compilable().map_err(|error| error.to_string())?;
        let range = if let [target] = targets
            && target.starts_with("clip:")
        {
            self.retain_audition_clip(target)?
        } else {
            self.retain_audition_objects(targets)?
        };
        if !range.start.is_finite()
            || !range.end.is_finite()
            || range.start < 0.
            || range.end <= range.start
        {
            return Err("Selected Score Objects have no playable render range.".into());
        }
        let project = self.current.as_mut().ok_or("No project is loaded.")?;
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

    fn retain_audition_clip(&mut self, target: &str) -> Result<Span, String> {
        let (_, path) = self
            .placed_clip_address(target)
            .map_err(|error| error.to_string())?;
        let [group, layer, item] = path[..] else {
            return Err("Select a Score Track clip to preview it.".into());
        };
        let project = self.current.as_mut().ok_or("No project is loaded.")?;
        let score = &mut project.score;
        let clip = score
            .placed_clip(&path)
            .ok_or("The selected AudioClip is no longer available.")?;
        let (start, duration) = clip.bounds(score.time_context())?;
        let Group::Tracks { layers, .. } = &mut score.groups[group] else {
            return Err("Select a Score Track clip to preview it.".into());
        };
        let track = &mut layers[layer];
        // Clip identity slots are after the object's backing slots, independent
        // of the clip's authored interleaving. The retained clip is now first.
        let (_, clip) = track.audio.swap_remove(item - track.objects.len());
        track.audio = vec![(0, clip)];
        track.objects.clear();
        track.muted = false;
        track.solo = false;
        layers.swap(0, layer);
        layers.truncate(1);
        score.groups.swap(0, group);
        score.groups.truncate(1);
        Ok(Span {
            start,
            end: start + duration,
        })
    }

    fn retain_audition_objects(&mut self, targets: &[String]) -> Result<Span, String> {
        let mut selected = Selection::default();
        let mut seen = HashSet::new();
        for target in targets {
            let (opaque, kind) = if let Some(group) = target.strip_prefix("group:") {
                (group, Kind::Group)
            } else if target.starts_with("clip:") {
                return Err("Select one AudioClip to preview it individually.".into());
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

        range.ok_or_else(|| "Selected Score Objects have no playable render range.".into())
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
    }
    if selection.whole && !root && end > start {
        Span::add(&mut span, Span { start, end });
    }
    Ok(span)
}

#[cfg(test)]
mod tests {
    use super::ProjectDocument;

    #[test]
    fn selected_zak_curve_and_reader_exclude_an_unrelated_layer() {
        let xml = include_str!("../../../../../fixtures/sine.blue")
            .replace(
                "aout poscil aenv * iamp, ifreq",
                "kZak zkr 3\naout poscil aenv * iamp * kZak, ifreq",
            )
            .replace(
                "    </soundObject>\n  </score>",
                r#"<soundLayer name="Selected Zak curve">
                    <soundObject type="ZakLineObject"><subjectiveDuration>2</subjectiveDuration>
                    <zakline channel="3" min="0" max="1" version="2">
                    <linePoint x="0" y="0"/><linePoint x="1" y="1"/>
                    </zakline></soundObject></soundLayer>
                    <soundLayer name="Unrelated">
                    <soundObject type="GenericScore"><subjectiveDuration>2</subjectiveDuration>
                    <score>i1 0 2 880 0.2</score></soundObject></soundLayer>
                    </soundObject></score>"#,
            )
            .replace(
                "</blueData>",
                "<globalOrcSco><globalOrc>zakinit 1, 8</globalOrc></globalOrcSco></blueData>",
            );
        let mut source = ProjectDocument::default();
        let report = source.load_xml(&xml, "zak-audition.blue", "zak-audition");
        assert!(report.ok, "{report:?}");
        let before = source.project().unwrap().checked_save_xml().unwrap();
        let timeline = source.keyed_score_timeline();
        let [reader, curve, _] = timeline[0].layers.as_slice() else {
            panic!("expected reader, Zak curve and unrelated layers");
        };
        let targets = [reader, curve].map(|layer| layer.objects[0].key.to_opaque_id());
        let audition = source.clone().into_audition_snapshot(&targets).unwrap();
        assert_eq!(audition.keyed_score_timeline()[0].layers.len(), 2);
        assert_ne!(audition.document_id(), source.document_id());
        let csd = audition.to_csd().unwrap();
        assert!(csd.contains("zakinit 1, 8"));
        assert!(csd.contains("kZak zkr 3"));
        assert!(csd.contains("zkw kline, 3"));
        assert!(csd.lines().any(|line| line == "i1\t0.0\t2\t440\t0.2"));
        assert!(csd.lines().any(|line| line == "i2\t0.0\t2\t0\t1\t1"));
        assert!(!csd.contains("\t880\t"));
        assert_eq!(source.revision(), 0);
        assert_eq!(
            source.project().unwrap().checked_save_xml().unwrap(),
            before
        );
    }
}
