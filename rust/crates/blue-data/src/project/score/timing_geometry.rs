//! Update derived score coordinates without replacing placements or their keys.
use super::{
    Content, Coordinate, Group, Object, SoundLayer,
    nodes::{ScoreNode, ScoreNodeKind},
};
use crate::{
    project::{
        BlueData, EditError,
        audio_clip::AudioClip,
        timing::{authored_time_for_beat, meter_edit_duration},
    },
    time::TimeContext,
};
use std::sync::Arc;

#[derive(Retained, Clone, Copy, Debug, PartialEq)]
struct ObjectTimes {
    start: Coordinate,
    duration: Coordinate,
    repeat: Option<Coordinate>,
}

impl ObjectTimes {
    fn from_object(object: &Object) -> Self {
        Self {
            start: object.basic.start,
            duration: object.basic.duration,
            repeat: object.basic.repeat,
        }
    }

    fn install(self, object: &mut Object) {
        object.basic.start = self.start;
        object.basic.duration = self.duration;
        object.basic.repeat = self.repeat;
    }

    fn prepare(
        self,
        context: &TimeContext,
        preserve_musical_beats: bool,
    ) -> Result<Self, EditError> {
        let resolve = |value, duration| {
            reproject(
                value,
                duration,
                self.start.beats,
                context,
                preserve_musical_beats,
            )
        };
        Ok(Self {
            start: resolve(self.start, false)?,
            duration: resolve(self.duration, true)?,
            repeat: self.repeat.map(|value| resolve(value, true)).transpose()?,
        })
    }
}

#[derive(Retained, Clone, Debug)]
pub(in crate::project) struct GeometryChange {
    context: Arc<TimeContext>,
    objects: Vec<(usize, ObjectTimes)>,
    audio: Vec<(usize, (crate::time::TimeValue, crate::time::TimeValue))>,
}

impl GeometryChange {
    /// Prepare only changed coordinates. Logical traversal slots remain stable
    /// because timing commands neither insert nor move any object or Track.
    pub(in crate::project) fn prepare(
        project: &BlueData,
        context: Arc<TimeContext>,
        preserve_musical_beats: bool,
    ) -> Result<Self, EditError> {
        let mut change = Self {
            context,
            objects: vec![],
            audio: vec![],
        };
        let old = &project.score.context;
        let mut slot = 0;
        let mut audio_slot = 0;
        for group in project.score.group_nodes() {
            if let ScoreNodeKind::Group(Group::Poly(object)) = group.0 {
                change.prepare_object(object, &mut slot, false, false)?;
            }
            let preserve_placements = preserve_musical_beats
                && !matches!(group.0, ScoreNodeKind::Group(Group::Patterns(_)));
            for child in group.children() {
                change.prepare_node(
                    child,
                    old,
                    &mut slot,
                    &mut audio_slot,
                    preserve_placements,
                    false,
                )?;
            }
        }
        for (_, object) in &project.score.library {
            change.prepare_node(
                ScoreNode(ScoreNodeKind::Placement(object)),
                old,
                &mut slot,
                &mut audio_slot,
                false,
                false,
            )?;
        }
        if let Some(clips) = &project.clips {
            for object in clips.sounds() {
                change.prepare_node(
                    ScoreNode(ScoreNodeKind::Placement(object)),
                    old,
                    &mut slot,
                    &mut audio_slot,
                    false,
                    true,
                )?;
            }
            for clip in clips.audio() {
                change.prepare_audio(clip, old, &mut audio_slot, false, true)?;
            }
        }
        Ok(change)
    }

    fn prepare_node(
        &mut self,
        node: ScoreNode<'_>,
        old: &TimeContext,
        slot: &mut usize,
        audio_slot: &mut usize,
        preserve_musical_beats: bool,
        scene_clip: bool,
    ) -> Result<(), EditError> {
        match node.0 {
            ScoreNodeKind::Placement(object) => {
                self.prepare_object(object, slot, preserve_musical_beats, scene_clip)?;
                if let Content::Frozen {
                    original: Some(original),
                    ..
                } = &object.content
                {
                    // The retained original is outside the arranged timeline.
                    self.prepare_node(
                        ScoreNode(ScoreNodeKind::Placement(original)),
                        old,
                        slot,
                        audio_slot,
                        false,
                        false,
                    )?;
                }
            }
            ScoreNodeKind::Clip { clip, .. } => {
                self.prepare_audio(clip, old, audio_slot, preserve_musical_beats, scene_clip)?;
            }
            _ => {}
        }
        for child in node.children() {
            self.prepare_node(child, old, slot, audio_slot, preserve_musical_beats, false)?;
        }
        Ok(())
    }

    fn prepare_object(
        &mut self,
        object: &Object,
        slot: &mut usize,
        preserve_musical_beats: bool,
        scene_clip: bool,
    ) -> Result<(), EditError> {
        let before = ObjectTimes::from_object(object);
        let after = before.prepare(&self.context, preserve_musical_beats)?;
        if scene_clip && (after.start.beats != 0. || after.duration.beats <= 0.) {
            return Err(EditError::TimingCoordinate);
        }
        if after != before {
            self.objects.push((*slot, after));
        }
        *slot += 1;
        Ok(())
    }

    fn prepare_audio(
        &mut self,
        clip: &AudioClip,
        old: &TimeContext,
        slot: &mut usize,
        preserve_musical_beats: bool,
        scene_clip: bool,
    ) -> Result<(), EditError> {
        let (start, duration) = clip.authored_placement();
        let start = resolve(start, false, old)?;
        let duration = resolve(duration, true, old)?;
        let start_after = reproject(
            start,
            false,
            start.beats,
            &self.context,
            preserve_musical_beats,
        )?;
        let duration_after = reproject(
            duration,
            true,
            start.beats,
            &self.context,
            preserve_musical_beats,
        )?;
        if scene_clip && (start_after.beats != 0. || duration_after.beats <= 0.) {
            return Err(EditError::TimingCoordinate);
        }
        let after = (start_after.authored, duration_after.authored);
        if after != (start.authored, duration.authored) {
            self.audio.push((*slot, after));
        }
        *slot += 1;
        Ok(())
    }

    pub(in crate::project) fn swap(&mut self, project: &mut BlueData) {
        // Only linear history can replay this delta, at its matching topology.
        let mut objects = self.objects.iter_mut().peekable();
        let mut slot = 0;
        let mut swap_object = |object: &mut Object| {
            if objects.peek().is_some_and(|(at, _)| *at == slot) {
                let (_, next) = objects.next().expect("checked timing slot");
                let previous = ObjectTimes::from_object(object);
                next.install(object);
                *next = previous;
            }
            slot += 1;
        };
        let mut audio = self.audio.iter_mut().peekable();
        let mut audio_slot = 0;
        let mut swap_audio = |clip: &mut AudioClip| {
            if audio.peek().is_some_and(|(at, _)| *at == audio_slot) {
                let (_, next) = audio.next().expect("checked audio timing slot");
                let previous = clip.authored_placement();
                clip.set_placement(next.0, next.1);
                *next = previous;
            }
            audio_slot += 1;
        };
        for group in &mut project.score.groups {
            match group {
                Group::Poly(object) => visit_object_mut(object, &mut swap_object, &mut swap_audio),
                Group::Patterns(patterns) => {
                    for row in &mut patterns.rows {
                        visit_object_mut(&mut row.object, &mut swap_object, &mut swap_audio);
                    }
                }
                Group::Tracks { layers, .. } => {
                    visit_layers_mut(layers, &mut swap_object, &mut swap_audio)
                }
            }
        }
        for (_, object) in &mut project.score.library {
            visit_object_mut(object, &mut swap_object, &mut swap_audio);
        }
        if let Some(clips) = &mut project.clips {
            for object in clips.sounds_mut() {
                visit_object_mut(object, &mut swap_object, &mut swap_audio);
            }
            for clip in clips.audio_mut() {
                swap_audio(clip);
            }
        }
        debug_assert!(objects.next().is_none() && audio.next().is_none());
        std::mem::swap(&mut project.score.context, &mut self.context);
    }
}

impl super::Score {
    /// Resolve a detached object's authored times against the project's maps.
    pub(super) fn resolve_live_timing(
        &self,
        object: &mut Object,
    ) -> Result<(), crate::project::CompileError> {
        let context = self.time_context();
        let mut failed = false;
        visit_object_mut(
            object,
            &mut |object| {
                let timing = &mut object.basic;
                for (value, duration) in [
                    (Some(&mut timing.start), false),
                    (Some(&mut timing.duration), true),
                    (timing.repeat.as_mut(), true),
                ] {
                    let Some(value) = value else { continue };
                    match resolve(value.authored, duration, context) {
                        Ok(resolved) => *value = resolved,
                        Err(_) => failed = true,
                    }
                }
            },
            &mut |_| {},
        );
        if failed {
            return Err(crate::project::CompileError::new(
                "/blueData/liveData/liveObjectBins",
                "A time is outside the project's timing maps.",
            ));
        }
        Ok(())
    }
}

fn visit_object_mut(
    object: &mut Object,
    visit_object: &mut impl FnMut(&mut Object),
    visit_audio: &mut impl FnMut(&mut AudioClip),
) {
    visit_object(object);
    match &mut object.content {
        Content::Poly(poly) => visit_layers_mut(&mut poly.layers, visit_object, visit_audio),
        Content::Frozen {
            original: Some(original),
            ..
        } => {
            visit_object_mut(original, visit_object, visit_audio);
        }
        _ => {}
    }
}

fn visit_layers_mut(
    layers: &mut [SoundLayer],
    visit_object: &mut impl FnMut(&mut Object),
    visit_audio: &mut impl FnMut(&mut AudioClip),
) {
    for layer in layers {
        for object in &mut layer.objects {
            visit_object_mut(object, visit_object, visit_audio);
        }
        for (_, clip) in &mut layer.audio {
            visit_audio(clip);
        }
    }
}

fn resolve(
    authored: crate::time::TimeValue,
    duration: bool,
    context: &TimeContext,
) -> Result<Coordinate, EditError> {
    Coordinate::from_authored(authored, duration, context).map_err(|_| EditError::TimingCoordinate)
}

pub(super) fn check_standalone_timing(object: &Object) -> Result<(), EditError> {
    // A small absolute shift can change how many repeats fit. Allow only
    // conversion roundoff relative to the size of the resolved beat.
    fn same_beat(left: f64, right: f64) -> bool {
        (left - right).abs() <= 8. * f64::EPSILON * left.abs().max(right.abs())
    }

    fn check(node: ScoreNode<'_>, standalone: &TimeContext) -> Result<(), EditError> {
        if let ScoreNodeKind::Placement(object) = node.0 {
            let before = ObjectTimes::from_object(object);
            // Resolve without re-encoding. Equivalent tempo maps can differ by
            // a few floating-point steps when converting seconds to beats.
            let after = before.prepare(standalone, false)?;
            if !same_beat(before.start.beats, after.start.beats)
                || !same_beat(before.duration.beats, after.duration.beats)
                || before
                    .repeat
                    .zip(after.repeat)
                    .is_some_and(|(a, b)| !same_beat(a.beats, b.beats))
            {
                return Err(EditError::StandaloneTimingMismatch);
            }
        }
        for child in node.stored_children() {
            check(child, standalone)?;
        }
        Ok(())
    }

    // Match Object::read_live_cell, used for standalone SoundObject resources.
    let standalone = TimeContext::new(Default::default()).expect("valid default time context");
    check(ScoreNode(ScoreNodeKind::Placement(object)), &standalone)
}

fn close_beat(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-9_f64.max(16. * f64::EPSILON * left.abs().max(right.abs()))
}

fn reproject(
    before: Coordinate,
    duration: bool,
    onset: f64,
    context: &TimeContext,
    preserve_musical_beats: bool,
) -> Result<Coordinate, EditError> {
    let base = before.authoring_base();
    let resolved = resolve(before.authored, duration, context);
    if !preserve_musical_beats || !matches!(base, "BBT" | "BBST" | "BBF") {
        return resolved;
    }
    // Match Electron's meter-at-onset encoding even if the old duration
    // resolves to the same length (three beats becomes one bar in 3/4).
    if duration
        && let Ok(authored) = meter_edit_duration(before.beats, base, onset, context)
        && let Ok(value) = resolve(authored, true, context)
        && close_beat(before.beats, value.beats)
    {
        return Ok(value);
    }
    if let Ok(value) = resolved
        && close_beat(before.beats, value.beats)
    {
        return Ok(value);
    }
    let authored = authored_time_for_beat(before.beats, base, duration, context)
        .map_err(|_| EditError::TimingCoordinate)?;
    let value = resolve(authored, duration, context)?;
    if !close_beat(before.beats, value.beats) {
        return Err(EditError::TimingCoordinate);
    }
    Ok(value)
}
