//! Isolate selected Score placements in a detached playback document.
//! The project orchestra, global score and mixer remain the playback context.
use super::{
    AuditionTiming, Content, Group, Object, PolyObject, SoundLayer, TimeBehavior,
    render::MAX_REPEAT_EVENTS,
};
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
    fn new(start: f64, end: f64) -> Result<Self, String> {
        if !start.is_finite() || !end.is_finite() {
            return Err("Selected Score Objects do not have a finite render range.".into());
        }
        Ok(Self { start, end })
    }

    fn union(self, next: Self) -> Self {
        Self {
            start: self.start.min(next.start),
            end: self.end.max(next.end),
        }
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
        self.set_revision(0);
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
        let mut range: Option<Span> = None;
        let mut repeat_budget = MAX_REPEAT_EVENTS;
        for (slot, mut group) in std::mem::take(&mut project.score.groups)
            .into_iter()
            .enumerate()
        {
            let Some(selection) = selected.child(slot) else {
                continue;
            };
            let spans = match &mut group {
                Group::Poly(root) => {
                    if root.basic.start.beats != 0. {
                        return Err(
                            "Audition of an offset top-level PolyObject is unavailable.".into()
                        );
                    }
                    retain_object(root, selection, f64::INFINITY, true, &mut repeat_budget)?
                }
                Group::Tracks { layers, .. } if !selection.whole => {
                    retain_layers(layers, selection, f64::INFINITY, &mut repeat_budget)?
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
            for span in spans {
                range = Some(range.map_or(span, |previous| previous.union(span)));
            }
            project.score.groups.push(group);
        }

        range.ok_or_else(|| "Selected Score Objects have no playable render range.".into())
    }
}

fn retain_layers(
    layers: &mut Vec<SoundLayer>,
    selection: &Selection,
    before: f64,
    repeat_budget: &mut usize,
) -> Result<Vec<Span>, String> {
    let mut spans = vec![];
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
            spans.extend(retain_object(
                &mut object,
                pick,
                before,
                false,
                repeat_budget,
            )?);
            layer.objects.push(object);
        }
        layers.push(layer);
    }
    Ok(spans)
}

fn retain_object(
    object: &mut Object,
    selection: &Selection,
    before: f64,
    root: bool,
    repeat_budget: &mut usize,
) -> Result<Vec<Span>, String> {
    let timing = &object.basic;
    let start = timing.start.beats;
    let duration = timing.duration.beats;
    let authored = Span::new(start, start + duration)?;
    if matches!(object.content, Content::Comment(_)) {
        return Ok(vec![]);
    }
    if selection.whole && !root {
        if let Content::Poly(poly) = &mut object.content {
            // Selecting a parent retains all descendants for playback. Its
            // authored span counts once, even if a child was also requested.
            unmute_selected_poly(poly);
        }
        return Ok((duration > 0. && start < before)
            .then_some(authored)
            .into_iter()
            .collect());
    }
    let Content::Poly(poly) = &mut object.content else {
        return Ok(vec![]);
    };

    // Derive the pre-transform extent from the original graph. Like Electron's
    // audition-project.ts, this never generates an unselected object for timing.
    let source_span = if timing.behavior == TimeBehavior::None {
        0.
    } else {
        authored_child_span(poly)?
    };
    let scale = if timing.behavior == TimeBehavior::Scale && source_span > 0. {
        duration / source_span
    } else {
        1.
    };
    if !scale.is_finite() {
        return Err("Selected Score Objects do not have a finite render range.".into());
    }
    let repeat = (source_span > 0.
        && matches!(
            timing.behavior,
            TimeBehavior::Repeat | TimeBehavior::RepeatClassic
        ))
    .then(|| {
        timing
            .repeat
            .map(|point| point.beats)
            .filter(|point| *point > 0.)
            .unwrap_or(source_span)
    });
    let clipped = timing.behavior == TimeBehavior::Repeat;
    let limit = if scale > 0. {
        (before - start) / scale
    } else {
        f64::INFINITY
    };
    let mut child_limit = limit;
    if let Some(period) = repeat {
        if clipped {
            child_limit = limit.min(duration).min(period);
        } else if duration <= period {
            child_limit = limit.min(duration);
        }
    }
    let mut spans = retain_layers(&mut poly.layers, selection, child_limit, repeat_budget)?;
    if let Some(period) = repeat {
        spans = repeat_spans(spans, period, duration, clipped, limit, repeat_budget)?;
    }
    let mut latest = authored.end;
    for span in &mut spans {
        *span = Span::new(start + scale * span.start, start + scale * span.end)?;
        latest = latest.max(span.end);
    }
    spans.retain(|span| span.end > span.start);
    poly.audition = AuditionTiming {
        source_span: (timing.behavior != TimeBehavior::None).then_some(source_span),
        render_end: (latest > authored.end).then_some(latest),
    };
    Ok(spans)
}

fn unmute_selected_poly(poly: &mut PolyObject) {
    for layer in &mut poly.layers {
        layer.muted = false;
        layer.solo = false;
        for child in &mut layer.objects {
            if let Content::Poly(inner) = &mut child.content {
                unmute_selected_poly(inner);
            }
        }
    }
}

fn authored_child_span(poly: &PolyObject) -> Result<f64, String> {
    poly.layers
        .iter()
        .flat_map(|layer| &layer.objects)
        .try_fold(0_f64, |latest, child| {
            let start = child.basic.start.beats;
            let span = Span::new(start, start + child.basic.duration.beats)?;
            Ok(latest.max(span.end))
        })
}

fn repeat_spans(
    mut source: Vec<Span>,
    period: f64,
    duration: f64,
    clipped: bool,
    before: f64,
    budget: &mut usize,
) -> Result<Vec<Span>, String> {
    if source.is_empty() {
        return Ok(source);
    }
    source.sort_by(|a, b| a.start.partial_cmp(&b.start).expect("finite span"));
    let mut output = vec![];
    let mut offset = 0.;
    while offset + source[0].start < before && (!clipped || offset < duration) {
        // Charge even candidates discarded by the cycle boundary. Use the
        // compiler's work limit across the projection, including nested repeats.
        *budget = budget
            .checked_sub(source.len())
            .ok_or("Audition repeat exceeds 8192 candidate events.")?;
        let next = offset + period;
        if !next.is_finite() || next <= offset {
            return Err("Audition repeat period cannot advance to the next cycle.".into());
        }
        let last = next >= duration;
        let boundary = next.min(duration);
        for span in &source {
            let start = offset + span.start;
            if start >= before || (clipped && start >= boundary) {
                break;
            }
            if !clipped && last && span.end > duration - offset {
                break;
            }
            let end = offset + span.end;
            output.push(Span::new(
                start,
                if clipped { end.min(boundary) } else { end },
            )?);
        }
        if last {
            break;
        }
        offset = next;
    }
    Ok(output)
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
