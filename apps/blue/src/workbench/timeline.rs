//! One beat axis for the score and its time rulers, independent of app zoom.
pub(in crate::workbench) mod audio;
mod bar;
mod curves;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use curves::{CurveDisplay, CurveFrame};
mod drag;
mod files;
mod guides;
mod layer_controls;
mod layer_selection;
mod manager;
use crate::style::{palette, unit};
use drag::{DragGuard, DragSpace};
pub(super) use layer_controls::automation::AutomationRequest;
use layer_controls::{
    LayerActivity, LayerHeader, LayerPosition,
    automation::{AutomationUi, Catalog},
};
mod marker_controls;
mod markers;
mod multi;
pub(super) use multi::RangeRequest;
use multi::{MultiLine, RangeItem, RangeLayout};
pub(super) mod marks;
pub(super) mod note_processors;
mod pattern_layers;
mod pattern_transfer;
pub(super) use pattern_transfer::CellEdit;
mod placement;
mod playhead;
mod press;
mod ruler;
mod selection;
mod split;
pub(super) use split::SplitWidthChanged;
mod section;
mod structure;
use section::{Section, SectionKind, SourceKind};
mod timing;
mod timing_rows;
use crate::{
    engine::{Player, input::routing::FocusedTarget},
    project::ProjectEditor,
};
use blue_data::project::{
    AutomationRangeRow, MarkerEdit, MarkerPatch, MarkerState, ProjectOperation, Transport,
    TransportPatch,
};
use markers::MarkerActivity;
use placement::{PlacementGesture, PlacementHit};
use ruler::Gesture;
use selection::{BarHit, PastePoint, ScoreLayout};
pub(super) use selection::{ClipboardCommand, LibraryPaste, ScoreClipboardRequest, SelectScores};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};
pub(super) use structure::FreezeRequest;
use structure::StructureMenu;
pub(super) use timing::{TimingMap, TimingRequest};

use blue_data::project::{
    KeyedTimelineClip as TimelineClip, KeyedTimelineGroup as TimelineGroup,
    KeyedTimelineLayer as TimelineLayer, KeyedTimelineObject as TimelineObject, LayerKey,
    PlacementKey,
};
use gpui_kit::{
    component::{
        Disableable, WindowExt,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};

const HEADER: f32 = crate::style::rem_value(200. + 12.);
const FIT_TICK: f32 = 4.;
const MAX_TICKS: usize = 1024;
const MAX_AXIS_WIDTH: f32 = (MAX_TICKS + 1) as f32 * FIT_TICK;
const MAX_CUE_X: f32 = MAX_AXIS_WIDTH - crate::style::rem_value(4.);
const RULER_HEIGHT: f32 = crate::style::rem_value(20.);
const ROW: f32 = crate::style::rem_value(22.);
const MAX_ZOOM: u8 = 5;

// The beat interval grows with the score. Even extreme coordinates must
// never allocate a widget per beat or feed infinity to the layout engine.
#[derive(Clone, Copy)]
struct Axis {
    // Index of the first grid line. Keeping this separate from the
    // interval avoids subtracting potentially extreme authored beats.
    first: f64,
    interval: f64,
    spacing: f32,
    ticks: usize,
    header: f32,
    max_zoom_factor: f64,
    ruler_horizon: f64,
}

impl Axis {
    fn new<'a>(
        layers: impl Iterator<Item = &'a TimelineLayer>,
        zoom: u8,
        transport: Option<&Transport>,
    ) -> Self {
        let (mut low, mut high) = (0_f64, 8_f64);
        for layer in layers {
            // The fixed-height Pattern rows contain templates, not placements.
            // Even an empty grid can have a source with its own start and span.
            if layer.default_height.is_none() {
                high = high.max(layer.pattern_end_beat as f64);
                continue;
            }
            let objects = layer
                .objects
                .iter()
                .map(|o| (o.start_beat, o.duration_beats));
            let clips = layer
                .clips
                .iter()
                .filter_map(|clip| clip.start_beat.zip(clip.duration_beats));
            for (start, duration) in objects.chain(clips) {
                low = low.min(start);
                high = high.max((start + duration).min(f64::MAX));
            }
        }
        if let Some(t) = transport {
            high = high.max(t.score_end);
        }
        // Match the room Electron leaves beyond the score's authored content.
        let ruler_horizon = (high + 16.).max(80.);
        let extent = transport.map_or(high, |t| {
            t.markers.iter().fold(
                high.max(t.patch.range.start).max(t.patch.range.end),
                |end, (_, beat)| end.max(*beat),
            )
        });
        if let Some(t) = transport.filter(|_| low == 0.) {
            let base = t.ruler_pixels_per_beat() / f64::from(crate::style::BASE_REM);
            let limit = (f64::from(MAX_AXIS_WIDTH - FIT_TICK) / (high.ceil() + 1.))
                .min(f64::from(MAX_CUE_X) / extent);
            if base > 0. && base <= limit {
                let max_zoom_factor = (limit / base).min(f64::from(1 << MAX_ZOOM));
                let scale = base * 2_f64.powi(i32::from(zoom)).min(max_zoom_factor);
                let interval = 2_f64.powf((f64::from(FIT_TICK) / scale).log2().ceil().max(0.));
                let spacing = scale * interval;
                let mut rounded = spacing as f32;
                if f64::from(rounded) > spacing {
                    rounded = rounded.next_down();
                }
                let mut axis = Self {
                    first: 0.,
                    interval,
                    spacing: rounded,
                    ticks: 0,
                    header: HEADER,
                    max_zoom_factor,
                    ruler_horizon: ruler_horizon.max(extent),
                };
                axis.extend_to(extent);
                return axis;
            }
        }
        // Divide before subtracting to avoid overflow for a wide mixed-sign span.
        let step = 2_f64.powf((extent / 8. - low / 8.).log2().ceil() - f64::from(zoom));
        let first = (low / step).floor();
        let ticks = ((extent / step).ceil() - first) as usize;
        Self {
            first,
            interval: step,
            spacing: FIT_TICK,
            ticks,
            header: HEADER,
            max_zoom_factor: f64::from(1 << MAX_ZOOM),
            ruler_horizon: ruler_horizon.max(extent),
        }
    }

    fn slots(self) -> usize {
        ((MAX_AXIS_WIDTH / self.spacing).ceil() as usize).min(MAX_TICKS + 1)
    }

    fn max_zoom_step(self) -> u8 {
        self.max_zoom_factor.log2().ceil() as u8
    }

    // Ranges, markers and release tails can extend past the authored score.
    // Include them at the current scale while they fit in the bounded axis.
    fn extend_to(&mut self, beat: f64) {
        if !beat.is_finite() {
            return;
        }
        let slots = self.slots();
        let last_cue = f64::from(MAX_CUE_X) / f64::from(self.spacing);
        while beat / self.interval - self.first > last_cue {
            let end = self.first + self.ticks as f64;
            self.interval *= 2.;
            self.first = (self.first * 0.5).floor();
            self.ticks = ((end * 0.5).ceil() - self.first) as usize;
        }
        self.ticks = self
            .ticks
            .max(((beat / self.interval - self.first).ceil() as usize).min(slots - 1));
    }

    fn width(self) -> f32 {
        (((self.ticks + 1) as f32) * self.spacing).min(MAX_AXIS_WIDTH)
    }

    fn pixels_per_beat(self) -> f64 {
        f64::from(self.spacing) * f64::from(crate::style::BASE_REM) / self.interval
    }

    fn grid_beat(self, tick: usize) -> f64 {
        ((self.first + tick as f64) * self.interval).clamp(-f64::MAX, f64::MAX)
    }

    fn x(self, beat: f64) -> f32 {
        (((beat / self.interval - self.first) * f64::from(self.spacing)) as f32)
            .clamp(0., self.width())
    }

    fn beat(self, x: f32) -> f64 {
        ((self.first + f64::from(x.clamp(0., self.width())) / f64::from(self.spacing))
            * self.interval)
            .clamp(-f64::MAX, f64::MAX)
    }

    #[cfg(test)]
    fn bounds(self, item: &TimelineObject) -> (f32, f32) {
        self.bounds_at(item.start_beat, item.duration_beats)
    }

    fn bounds_at(self, start: f64, duration: f64) -> (f32, f32) {
        let left = self.x(start);
        // Give very short and zero-duration objects a visible marker.
        let width = (duration / self.interval * f64::from(self.spacing)) as f32;
        (left, width.max(0.5).min(self.width() - left))
    }

    // Pack painted extents, including minimum-width markers, into temporary
    // lanes. The same layer can contain several objects at exactly one beat.
    fn lanes(self, items: impl Iterator<Item = (f64, f64)>) -> (Vec<usize>, usize) {
        let mut edges = Vec::with_capacity(items.size_hint().0 * 2);
        let mut len = 0;
        for (index, (start, duration)) in items.enumerate() {
            len = index + 1;
            // Project each shared endpoint once in f64. Adding rounded
            // screen widths makes adjacent objects collide at fractional zoom.
            let position = |beat: f64| {
                ((beat / self.interval - self.first) * f64::from(self.spacing))
                    .clamp(0., f64::from(self.width()))
            };
            let left = position(start);
            // Round a shared decimal endpoint (e.g. 0.1 + 0.2) down
            // by one representable beat. Keep the sort comparator exact.
            let right = position((start + duration).next_down()).max(left + 0.5);
            edges.push((left, true, index));
            edges.push((right, false, index));
        }
        // Release ending lanes before reusing them for adjacent objects.
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut lanes = vec![0; len];
        let mut free = std::collections::BTreeSet::new();
        let mut count = 0;
        for (_, start, i) in edges {
            if start {
                lanes[i] = free.pop_first().unwrap_or_else(|| {
                    count += 1;
                    count - 1
                });
            } else {
                free.insert(lanes[i]);
            }
        }
        (lanes, count.max(1))
    }

    fn label(self, tick: usize) -> String {
        let value = (self.first + tick as f64) * self.interval;
        if !value.is_finite() {
            return String::new();
        }
        if value.abs() >= 1_000_000. {
            format!("{value:.3e}")
        } else {
            value.to_string()
        }
    }
}

pub(super) struct PickScore(pub String);
impl EventEmitter<PickScore> for Timeline {}
pub(super) struct InspectObject(pub PlacementKey);
pub(super) struct InspectPatternSource(pub String, pub PlacementKey);
impl EventEmitter<InspectPatternSource> for Timeline {}
pub(super) struct InspectTrackClip(pub String);
impl EventEmitter<InspectTrackClip> for Timeline {}
impl EventEmitter<InspectObject> for Timeline {}

pub(super) enum Navigate {
    Enter(PlacementKey),
    Ancestor(usize),
}
impl EventEmitter<Navigate> for Timeline {}
impl EventEmitter<SelectScores> for Timeline {}
impl EventEmitter<ClipboardCommand> for Timeline {}
impl EventEmitter<FreezeRequest> for Timeline {}
impl EventEmitter<ProjectOperation> for Timeline {}
impl EventEmitter<super::track_instrument::TrackInstrumentRequest> for Timeline {}

// These indices address a view within one immutable placement snapshot.
// Only the document's own GenericScore ID is ever used for an edit.
#[derive(Clone, Copy)]
struct Location(usize, usize, usize);

struct ScorePaint<'a> {
    host: AnyWindowHandle,
    root: Option<EntityId>,
    axis: Axis,
    rem: Pixels,
    layout: &'a ScoreLayout,
    object_window: Option<(Pixels, Pixels)>,
    selection: &'a Rc<[String]>,
    highlighted: &'a HashSet<&'a str>,
    guides: &'a Rc<guides::Guides>,
    curves: &'a Rc<CurveFrame>,
    ranges: &'a RangeLayout,
}

struct BarPlacement {
    location: Location,
    bounds: Bounds<Pixels>,
    layer: Option<LayerKey>,
}

#[cfg(test)]
#[derive(Debug, Default, PartialEq, Eq)]
struct TimelineWork {
    renders: usize,
    object_controls: std::cell::Cell<usize>,
    project_notifications: usize,
    player_notifications: usize,
    score_changes: usize,
}

pub(super) struct Timeline {
    owner: WeakEntity<super::Workbench>,
    #[cfg(test)]
    work: TimelineWork,
    #[cfg(test)]
    guide_probe: Option<guides::Probe>,
    pub(super) roll_draft: bool,
    pub(super) mixer_draft: bool,
    pub(super) follow_playhead: bool,
    saved_follow: bool,
    follow_session: Option<Arc<AtomicBool>>,
    painted_audition: Option<Arc<AtomicBool>>,
    project: Entity<ProjectEditor>,
    groups: Vec<TimelineGroup>,
    track_addresses: crate::workbench::clips::transfer::TrackAddresses,
    path: Vec<PlacementKey>,
    zoom: u8,
    wheel_zoom: Pixels,
    scroll: ScrollHandle,
    left_scroll: ScrollHandle,
    header_scroll: ScrollHandle,
    toolbar_scroll: ScrollHandle,
    synced_scroll: Rc<std::cell::Cell<Point<Pixels>>>,
    playhead_clip: Rc<std::cell::Cell<Bounds<Pixels>>>,
    split: split::Split,
    player: Entity<Player>,
    playhead: Option<playhead::Layout>,
    gesture: Option<Gesture>,
    marker_activity: Option<MarkerActivity>,
    timing_rows: timing_rows::TimingRows,
    marker_focus: FocusHandle,
    stroke: Option<pattern_layers::Stroke>,
    stroke_focus: FocusHandle,
    cells: pattern_transfer::Cells,
    placement: Option<PlacementGesture>,
    placement_focus: FocusHandle,
    track_copy_focus: FocusHandle,
    track_copy_target: Option<(String, u32)>,
    pub(super) paste_dialog:
        std::rc::Weak<std::cell::Cell<Option<gpui_kit::component::dialog::DialogId>>>,
    structure_generation: u64,
    objective_measurement: Option<ObjectiveMeasurement>,
    audio_picker: audio::import::ImportToken,
    file_ghost: Option<files::FileGhost>,
    file_length: Option<files::FileLength>,
    audio_gesture: Option<audio::ClipGesture>,
    structure_popup: Option<structure::OpenMenu>,
    manager: Option<manager::OpenManager>,
    layer_activity: Option<LayerActivity>,
    layer_more: Option<LayerKey>,
    layer_selection: layer_selection::LayerSelection,
    layer_focus: FocusHandle,
    resize_focus: Option<(LayerKey, FocusHandle)>,
    automation: AutomationUi,
    curves: CurveDisplay,
    multi: MultiLine,
    paste_point: Option<PastePoint>,
    last_start: Option<f64>,
    reveal_range_start: bool,
    focus: FocusHandle,
}

// A confirmed Score session can temporarily override the saved preference.
// The same run may briefly have no clock between loop passes.
fn score_follow_change(
    previous: &mut Option<Arc<AtomicBool>>,
    observed: Option<(Arc<AtomicBool>, bool)>,
    (follow, on_start): (bool, bool),
) -> Option<bool> {
    if let Some((run, confirmed)) = observed {
        if previous
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &run))
        {
            return None;
        }
        if confirmed {
            *previous = Some(run);
            return Some(follow || on_start);
        }
    }
    previous.take().map(|_| follow)
}

enum PressTarget {
    Geometry,
    SharedTextOnly,
    LayerControl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScoreWheel {
    Height,
    Zoom,
    Scroll,
}

// A coarse Ctrl wheel on Windows/Linux belongs to height even over a spacer.
// A small precise Ctrl delta can instead be a trackpad pinch.
fn score_wheel(event: &ScrollEvent, mac: bool) -> ScoreWheel {
    let mods = event.modifiers;
    let height = if mac {
        mods.platform
    } else {
        mods.control
            && (!event.delta.precise() || event.delta.pixel_delta(px(60.)).y.abs() >= px(50.))
    };
    if height && !mods.alt && !mods.shift {
        ScoreWheel::Height
    } else if mods.alt || (mods.control && !mods.shift) {
        ScoreWheel::Zoom
    } else {
        ScoreWheel::Scroll
    }
}

/// The Score holds the cancellation bit outside the future. Cancelling a GPUI
/// task alone can defer dropping its captures until the executor polls it.
struct ObjectiveMeasurement {
    cancelled: Arc<AtomicBool>,
    _task: Task<()>,
    _subscriptions: [Subscription; 4],
}

impl Drop for ObjectiveMeasurement {
    fn drop(&mut self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

impl Timeline {
    fn advance_structure_generation(&mut self) {
        self.objective_measurement = None;
        self.structure_generation += 1;
    }

    fn cancel_objective_measurement(&mut self, generation: u64) -> bool {
        self.structure_generation == generation && self.objective_measurement.take().is_some()
    }

    // Settle before borrowing the Timeline mutably. Only shared text can
    // advance the revision for geometry-dependent gestures. A discrete
    // layer control rechecks the stable layer key after field settlement.
    fn prepare_press(
        timeline: &WeakEntity<Self>,
        target: PressTarget,
        document: &str,
        revision: u32,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<u32> {
        let entity = timeline.upgrade()?;
        let timeline = entity.read(cx);
        let project = timeline.project.clone();
        let current = &project.read(cx).transport()?.patch;
        if current.document != document
            || current.revision != revision
            || !project.read(cx).can_prepare_edit()
            || window.has_active_dialog(cx)
        {
            return None;
        }
        let owner = entity.read(cx).owner.upgrade()?;
        if owner.read(cx).timeline_host(cx) != Some(window.window_handle()) {
            return None;
        }
        if matches!(target, PressTarget::SharedTextOnly)
            && !Self::allow_score_press(&entity, &owner, window, cx)
        {
            return None;
        }
        if project.read(cx).pending(cx)
            && !owner.update(cx, |s, cx| s.settle_project_text(window, cx))
        {
            return None;
        }
        if matches!(target, PressTarget::LayerControl)
            && (owner.read(cx).competing_project_draft(cx) || owner.read(cx).timeline_renaming(cx))
            && !owner.update(cx, |s, cx| s.settle_timeline_edits(window, cx))
        {
            return None;
        }
        let current = &project.read(cx).transport()?.patch;
        (current.document == document).then_some(current.revision)
    }

    pub(super) fn set_follow_playhead(&mut self, enabled: bool, cx: &mut Context<Self>) -> bool {
        if self.follow_playhead == enabled {
            return false;
        }
        self.follow_playhead = enabled;
        cx.notify();
        true
    }

    pub(super) fn observe_score_follow(
        &mut self,
        observed: Option<(Arc<AtomicBool>, bool)>,
        cx: &mut Context<Self>,
    ) -> bool {
        score_follow_change(
            &mut self.follow_session,
            observed,
            crate::settings::follow_preferences(cx),
        )
        .is_some_and(|enabled| self.set_follow_playhead(enabled, cx))
    }

    fn sync_saved_follow(&mut self, cx: &mut Context<Self>) {
        let (follow, _) = crate::settings::follow_preferences(cx);
        if self.saved_follow != follow {
            self.saved_follow = follow;
            self.set_follow_playhead(follow, cx);
        }
    }

    fn inline_draft_blocked(&self, cx: &App) -> bool {
        self.roll_draft
            || self.mixer_draft
            || self
                .owner
                .upgrade()
                .is_some_and(|owner| owner.read(cx).effect_editing(cx))
    }

    #[cfg(test)]
    pub(super) fn score_rebuild_count(&self) -> usize {
        self.work.score_changes
    }

    pub(super) fn new(
        project: Entity<ProjectEditor>,
        groups: Vec<TimelineGroup>,
        player: Entity<Player>,
        owner: WeakEntity<super::Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        audio::sync_frozen_sources(&groups, &project, cx);
        cx.subscribe(
            &project,
            |this, project, change: &crate::project::ScoreChanged, cx| {
                let Some(history) = project.read(cx).history() else {
                    return;
                };
                this.groups = history.document().keyed_score_timeline();
                this.track_addresses = crate::workbench::clips::transfer::track_addresses(
                    history.document(),
                    &this.groups,
                );
                this.timing_rows
                    .replace(history.document().score_timing().ok());
                let depth = this.resolve_path(|_| {}).1;
                if depth != this.path.len() {
                    this.path.truncate(depth);
                    this.layer_selection = Default::default();
                } else {
                    this.reconcile_layer_selection();
                }
                let revision = history.document().revision();
                audio::sync_frozen_sources(&this.groups, &project, cx);
                this.cancel_placement(cx);
                this.track_copy_target = change
                    .added_clip
                    .clone()
                    .or_else(|| this.track_copy_target.take().map(|(target, _)| target))
                    .and_then(|target| {
                        this.track_clip(&target)
                            .is_some()
                            .then_some((target, revision))
                    });
                this.cancel_layer_activity(cx);
                #[cfg(test)]
                {
                    this.work.score_changes += 1;
                }
                cx.notify();
            },
        )
        .detach();
        cx.subscribe(
            &project,
            |this, project, _: &crate::project::AutomationCatalogChanged, cx| {
                this.refresh_automation(&project, cx);
            },
        )
        .detach();
        let timing_view = project
            .read(cx)
            .history()
            .and_then(|history| history.document().score_timing().ok());
        let timing_rows = timing_rows::TimingRows::new(timing_view, cx);
        let mut automation = AutomationUi::default();
        let mut curves = CurveDisplay::default();
        let mut track_addresses = Default::default();
        if let Some(history) = project.read(cx).history() {
            track_addresses =
                crate::workbench::clips::transfer::track_addresses(history.document(), &groups);
            let catalog = Catalog::new(history.document().automation_snapshot(), &groups);
            curves.replace_catalog(&catalog);
            automation.replace_catalog(catalog);
        }
        cx.observe(&project, |this, project, cx| {
            // The projection can stay identical across a revision change.
            // Drop stale previews here even while the pane is hidden.
            let project = project.read(cx);
            this.cells.reconcile(project.transport());
            if this
                .gesture
                .as_ref()
                .is_some_and(|g| project.transport().map(|t| &t.patch) != Some(&g.base))
            {
                this.gesture = None;
            }
            if this
                .marker_activity
                .as_ref()
                .is_some_and(|g| !g.matches_project(project.marker_state()))
            {
                this.marker_activity = None;
            }
            #[cfg(test)]
            {
                this.work.project_notifications += 1;
            }
            cx.notify();
        })
        .detach();
        cx.observe(&player, |this, _, cx| {
            #[cfg(test)]
            {
                this.work.player_notifications += 1;
            }
            // The cached canvas captures the run it was drawn for. Refresh
            // on an audition transition even when the playhead is stationary.
            let current = this.player.read(cx).standalone_audition();
            if current.as_ref().map(Arc::as_ptr) != this.painted_audition.as_ref().map(Arc::as_ptr)
                || !this.stationary_progress(cx)
            {
                cx.notify();
            }
        })
        .detach();
        crate::settings::observe_follow(cx, Self::sync_saved_follow).detach();
        let (saved_follow, _) = crate::settings::follow_preferences(cx);
        Self {
            #[cfg(test)]
            work: TimelineWork::default(),
            #[cfg(test)]
            guide_probe: None,
            owner,
            player,
            playhead: None,
            follow_playhead: saved_follow,
            saved_follow,
            follow_session: None,
            painted_audition: None,
            roll_draft: false,
            mixer_draft: false,
            gesture: None,
            marker_activity: None,
            timing_rows,
            marker_focus: cx.focus_handle(),
            stroke: None,
            stroke_focus: cx.focus_handle(),
            cells: Default::default(),
            placement: None,
            placement_focus: cx.focus_handle(),
            track_copy_focus: cx.focus_handle(),
            track_copy_target: None,
            paste_dialog: Default::default(),
            structure_generation: 0,
            objective_measurement: None,
            audio_picker: Default::default(),
            file_ghost: None,
            file_length: None,
            audio_gesture: None,
            structure_popup: None,
            manager: None,
            layer_activity: None,
            layer_more: None,
            layer_selection: Default::default(),
            layer_focus: cx.focus_handle().tab_stop(true),
            resize_focus: None,
            automation,
            curves,
            multi: MultiLine::default(),
            paste_point: None,
            last_start: None,
            reveal_range_start: false,
            focus: cx.focus_handle(),
            project,
            groups,
            track_addresses,
            path: vec![],
            zoom: 0,
            wheel_zoom: px(0.),
            scroll: ScrollHandle::new(),
            left_scroll: ScrollHandle::new(),
            header_scroll: ScrollHandle::new(),
            toolbar_scroll: ScrollHandle::new(),
            synced_scroll: Rc::default(),
            playhead_clip: Rc::default(),
            split: split::Split::new(cx),
        }
    }

    pub(super) fn split_width(&self) -> f32 {
        self.split.width()
    }

    pub(super) fn set_split_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.split.set_width(width);
        cx.notify();
    }

    pub(super) fn reset_split_width(&mut self, cx: &mut Context<Self>) {
        self.split.reset_width();
        cx.notify();
    }

    fn refresh_automation(&mut self, project: &Entity<ProjectEditor>, cx: &mut Context<Self>) {
        let catalog = project
            .read(cx)
            .history()
            .map_or_else(Catalog::default, |history| {
                Catalog::new(history.document().automation_snapshot(), &self.groups)
            });
        self.curves.replace_catalog(&catalog);
        self.automation.replace_catalog(catalog);
        cx.notify();
    }

    // Local view positions change when a sibling is removed. Follow the
    // container keys and fall back to the nearest surviving ancestor.
    fn resolve_path(&self, mut visit: impl FnMut(&TimelineObject)) -> (Option<Section<'_>>, usize) {
        let mut parent: Option<Section<'_>> = None;
        for (depth, key) in self.path.iter().enumerate() {
            let found = match &parent {
                None => self.groups.iter().find_map(|g| Section::root(g).child(key)),
                Some(section) => section.child(key),
            };
            let Some((object, child)) = found else {
                return (parent, depth);
            };
            visit(object);
            parent = Some(child);
        }
        (parent, self.path.len())
    }
    fn sections(&self) -> Vec<Section<'_>> {
        self.sections_with_path(|_| {})
    }

    fn sections_with_path(&self, visit: impl FnMut(&TimelineObject)) -> Vec<Section<'_>> {
        if let (Some(section), _) = self.resolve_path(visit) {
            return vec![section];
        }
        self.groups.iter().map(Section::root).collect()
    }

    pub(super) fn surface_focus(&self) -> FocusHandle {
        self.placement_focus.clone()
    }

    fn suspend_follow_for_navigation(&mut self, cx: &mut Context<Self>) {
        if self.follow_session.is_some() {
            self.set_follow_playhead(false, cx);
        }
    }

    pub(super) fn reveal_start(&mut self, cx: &mut Context<Self>) {
        if self.path.is_empty() {
            self.suspend_follow_for_navigation(cx);
            self.reveal_range_start = true;
            cx.notify();
        }
    }

    pub(super) fn navigate(&mut self, location: &Navigate, cx: &mut Context<Self>) {
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        self.cancel_layer_activity(cx);
        self.cancel_automation(cx);
        self.curves.clear_pointer();
        self.curves.editor.reset();
        self.reset_multi_line(cx);
        self.advance_structure_generation();
        self.reveal_range_start = false;
        self.paste_point = None;
        self.layer_selection = Default::default();
        match location {
            Navigate::Enter(key) => self.path.push(key.clone()),
            Navigate::Ancestor(depth) => self.path.truncate(*depth),
        }
        self.scroll.set_offset(Point::default());
        self.left_scroll.set_offset(Point::default());
        self.header_scroll.set_offset(Point::default());
        self.synced_scroll.set(Point::default());
        cx.notify();
    }

    fn sync_scrolls(&self) -> bool {
        let prev = self.synced_scroll.get();
        let main = self.scroll.offset();
        let left_y = self.left_scroll.offset().y;
        let header_x = self.header_scroll.offset().x;
        let x = if main.x != prev.x {
            main.x
        } else if header_x != prev.x {
            header_x
        } else {
            main.x
        };
        let y = if main.y != prev.y {
            main.y
        } else if left_y != prev.y {
            left_y
        } else {
            main.y
        };
        let target = point(x, y);
        if main != target {
            self.scroll.set_offset(target);
        }
        if self.left_scroll.offset() != point(px(0.), y) {
            self.left_scroll.set_offset(point(px(0.), y));
        }
        if self.header_scroll.offset() != point(x, px(0.)) {
            self.header_scroll.set_offset(point(x, px(0.)));
        }
        self.synced_scroll.set(target);
        x != prev.x
    }

    fn header_width(&self, window: &Window) -> f32 {
        self.split.header_rem(window)
    }

    fn axis<'a>(
        &self,
        layers: impl Iterator<Item = &'a TimelineLayer>,
        transport: Option<&Transport>,
        pointer: Option<f64>,
        viewport_rem: f32,
        header_rem: f32,
    ) -> Axis {
        let mut axis = Axis::new(layers, self.zoom, transport);
        axis.header = header_rem;
        if let Some(transport) = transport {
            let extent = self.timing_rows.farthest_beat(transport);
            axis.extend_to(extent);
            axis.ruler_horizon = axis.ruler_horizon.max(extent);
            if let Some(beat) = pointer.filter(|beat| beat.is_finite()) {
                axis.extend_to(beat);
                axis.ruler_horizon = axis.ruler_horizon.max(beat);
            }
            let visible = f64::from(viewport_rem / axis.spacing);
            axis.ruler_horizon = axis
                .ruler_horizon
                .max((visible * axis.interval).min(f64::MAX));
            let horizon = axis.ruler_horizon / axis.interval - axis.first;
            let fill = (visible.max(horizon).ceil() as usize).min(axis.slots() - 1);
            axis.ticks = axis.ticks.max(fill);
        }
        axis
    }

    fn highlight_block(
        &self,
        item: &TimelineObject,
        highlighted: &HashSet<&str>,
        cx: &App,
    ) -> bool {
        if self
            .structure_popup
            .as_ref()
            .is_some_and(|popup| !popup.targets.is_empty())
        {
            return match &item.target {
                Some(id) => highlighted.contains(id.as_str()),
                None => highlighted.contains(item.key.to_opaque_id().as_str()),
            };
        }
        self.project.read(cx).inspected_object() == Some(&item.key)
            || highlighted.contains(selection::object_selection_target(item).as_str())
    }

    fn block(
        &self,
        placement: BarPlacement,
        item: &TimelineObject,
        paint: &ScorePaint<'_>,
        placement_enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        #[cfg(test)]
        self.work
            .object_controls
            .set(self.work.object_controls.get() + 1);
        let BarPlacement {
            location: Location(g, l, i),
            bounds,
            layer,
        } = placement;
        let ScorePaint {
            axis, rem, layout, ..
        } = *paint;
        let (start, duration) = self.placement_bounds(item);
        let placement_target = (self.placement_mode()
            && placement_enabled
            && (item.target.is_some() || layer.is_some())
            && self.project.read(cx).transport().is_some())
        .then(|| selection::object_selection_target(item));
        let placement_available = placement_target.is_some();
        let copy_focused = self.is_track_copy_target(&item.key.to_opaque_id(), cx);
        let copy_track_item = self.path.is_empty()
            && layer
                .as_ref()
                .is_some_and(|layer| self.track_addresses.contains_key(&layer.to_opaque_id()));
        let kind = item.kind.rsplit('.').next().unwrap_or(item.kind);
        let nested = SourceKind::from_class(item.kind) == SourceKind::Poly;
        let editor = match kind {
            "PianoRoll" if placement_enabled => Some("Edit piano roll"),
            "PatternObject" if placement_enabled => Some("Edit pattern"),
            "LineObject" if placement_enabled => Some("Edit lines"),
            "ZakLineObject" if placement_enabled => Some("Edit Zak lines"),
            "JMask" if placement_enabled => Some("Edit JMask"),
            "TrackerObject" if placement_enabled => Some("Edit tracker"),
            "Machine" if placement_enabled => Some("Edit Machine"),
            "PythonObject" if placement_enabled => Some("Edit Python script"),
            "JavaScriptObject" if placement_enabled => Some("Edit JavaScript"),
            "ClojureObject" if placement_enabled => Some("Edit Clojure script"),
            "Comment" if placement_enabled => Some("Edit comment"),
            "External" if placement_enabled => Some("Edit command and score"),
            "AudioFile" if placement_enabled => Some("Edit audio file"),
            _ => None,
        };
        let key = item.key.clone();
        let selected = if self.curves.mode == curves::ScoreMode::MultiLine {
            self.multi.selected(&key.to_opaque_id())
        } else {
            self.highlight_block(item, paint.highlighted, cx)
        };
        let target = item.target.clone();
        let name = if item.name.is_empty() {
            kind
        } else {
            &item.name
        };
        let action = if nested {
            "Inspect group · Double-click to open layers"
        } else if let Some(editor) = editor {
            editor
        } else if target.is_some() {
            "Edit score"
        } else {
            "Read only"
        };
        let tip = format!(
            "{name} · {kind}\nStart {} · {} beats\n{action}",
            start, duration
        );
        div()
            .id(SharedString::from(item.key.to_opaque_id()))
            .when(copy_focused, |el| el.track_focus(&self.track_copy_focus))
            // Objects occlude the scrolling canvas under them.
            .when(self.placement_mode(), |el| {
                self.audition_capture(el.block_mouse_except_scroll(), cx)
            })
            .debug_selector(move || format!("timeline-block-{g}-{l}-{i}"))
            .absolute()
            .left(bounds.left())
            .top(bounds.top())
            .w(bounds.size.width)
            .h(bounds.size.height)
            .overflow_hidden()
            .child(self.object_bar(
                item,
                selected,
                format!("{}{name}", if nested { "›  " } else { "" }),
                cx,
            ))
            .when(
                self.placement_mode()
                    && self.structure_popup.is_none()
                    && self
                        .paste_dialog
                        .upgrade()
                        .is_none_or(|id| id.get().is_none()),
                |el| {
                    el.tooltip(move |window, cx| crate::style::hint(tip.clone()).build(window, cx))
                },
            )
            .when_some(placement_target, |el, target| {
                self.placement_input(
                    el,
                    PlacementHit::new(
                        target,
                        (item.key.clone(), nested),
                        layer,
                        axis,
                        bounds.left() / rem,
                        bounds.size.width / rem,
                        (start, duration),
                    ),
                    layout,
                    cx,
                )
            })
            .when(
                self.placement_mode()
                    && !placement_available
                    && (nested || editor.is_some() || target.is_some() || copy_track_item),
                |el| {
                    el.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            if !this.placement_mode()
                                || this.settle_timeline_draft_on_press(window, cx)
                            {
                                return;
                            }
                            if copy_track_item {
                                this.focus_track_copy(key.to_opaque_id(), window, cx);
                            }
                            if let Some(id) = &target {
                                cx.emit(PickScore(id.clone()));
                            } else if nested && e.click_count == 2 {
                                cx.emit(Navigate::Enter(key.clone()));
                            } else if placement_enabled {
                                cx.emit(InspectObject(key.clone()));
                            }
                        }),
                    )
                },
            )
    }

    fn layer(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        section: &Section<'_>,
        objects: Vec<&TimelineObject>,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> (Stateful<Div>, Stateful<Div>) {
        let LayerPosition(g, l) = position;
        let ScorePaint {
            axis, rem, layout, ..
        } = *paint;
        let placement_enabled = section.placement_enabled;
        let track = section.kind == SectionKind::Tracks;
        let authored_clips = || {
            layer.clips.iter().filter_map(|clip| {
                clip.start_beat
                    .zip(clip.duration_beats)
                    .map(|bounds| (clip, bounds))
            })
        };
        let mut clips: Vec<_> = authored_clips().collect();
        let layer_id = layer.key.to_opaque_id();
        if let Some((target, destination)) = self.audio_preview_destination() {
            if destination == layer_id {
                if let Some(clip) = self.track_clip(target)
                    && let Some(bounds) = clip.start_beat.zip(clip.duration_beats)
                {
                    clips.push((clip, bounds));
                }
            } else {
                clips.retain(|(clip, _)| clip.key.to_opaque_id() != target);
            }
        }
        let object_bounds = |item: &TimelineObject| {
            let bounds = self.placement_bounds(item);
            if self.multi.active() {
                self.multi.bounds(&item.key.to_opaque_id(), bounds)
            } else {
                bounds
            }
        };
        let clip_bounds = |clip: &TimelineClip, bounds| {
            if let Some((bounds, _)) = self.audio_preview(&clip.key.to_opaque_id()) {
                bounds
            } else if self.multi.active() {
                self.multi.bounds(&clip.key.to_opaque_id(), bounds)
            } else {
                bounds
            }
        };
        let (lanes, count) = axis.lanes(
            objects.iter().map(|item| object_bounds(item)).chain(
                clips
                    .iter()
                    .map(|(clip, bounds)| clip_bounds(clip, *bounds)),
            ),
        );
        // Previews may change overlap. Keep the committed row heights so
        // captured vertical geometry and the viewport do not move with them.
        let height_lanes =
            if self.placement.is_some() || self.audio_gesture.is_some() || self.multi.active() {
                axis.lanes(
                    layer
                        .objects
                        .iter()
                        .map(|item| (item.start_beat, item.duration_beats))
                        .chain(authored_clips().map(|(_, bounds)| bounds)),
                )
                .1
            } else {
                count
            };
        let minimum = height_lanes as u64 * 18;
        let row_height = self
            .layer_height(layer)
            .max(crate::style::rem_value(minimum as f32));
        let lane_height = row_height / count as f32;
        let scope = self.structure_scope(placement_enabled, paint, cx);
        let bounds = |(start, duration), lane| {
            let (left, width) = axis.bounds_at(start, duration);
            Bounds {
                origin: point(rem * left, rem * (lane_height * lane as f32)),
                size: size(
                    rem * width,
                    rem * (lane_height - crate::style::rem_value(1.).min(lane_height * 0.1)),
                ),
            }
        };
        let blank = div()
            .id(SharedString::from(layer_id.clone()))
            .debug_selector(move || format!("timeline-lane-{g}-{l}"))
            .absolute()
            .inset_0();
        let blank = if section.kind == SectionKind::Patterns {
            self.pattern_grid(blank, position, layer, paint, cx)
        } else {
            self.background_input(
                blank,
                axis,
                layer.accepts_new_phrase.then(|| layer_id.clone()),
                layout,
                cx,
            )
        };
        let blank = if section.kind == SectionKind::Patterns
            && let Some(scope) = self.structure_scope(true, paint, cx)
        {
            self.structure_menu(blank, &scope, StructureMenu::Pattern(layer.key.clone()), cx)
        } else if layer.accepts_new_phrase
            && let Some(scope) = &scope
        {
            self.structure_menu(
                self.library_drop_target(blank, scope, layer_id.clone(), cx),
                scope,
                StructureMenu::Layer {
                    layer: layer_id,
                    pattern: layer.accepts_new_pattern_object,
                    piano: layer.accepts_new_piano_roll,
                    poly: layer.accepts_new_poly_object,
                    track,
                },
                cx,
            )
        } else {
            blank.into_any_element()
        };
        let midi_target = track.then(|| FocusedTarget::Track(layer.key.clone()));
        let midi_focused = midi_target.as_ref().is_some_and(|target| {
            self.project.read(cx).midi_routing.target().as_ref() == Some(target)
        });
        let file_marks = self.file_ghost_marks(section, &layer.key.to_opaque_id(), axis);
        let hovers_files = track && self.path.is_empty() && scope.is_some();
        let hover_layer = layer.key.to_opaque_id();
        let row_wheel = |row: Stateful<Div>| {
            row.when_some(self.scope_for_layer(layer, cx), |row, scope| {
                row.on_scroll(
                    cx.listener(move |s, event, w, cx| s.layer_wheel(&scope, track, event, w, cx)),
                )
            })
        };
        let track_press =
            midi_target.and_then(|_| self.track_press(layer, paint.host, paint.root, cx));
        let border_color = rgb(if midi_focused {
            palette::FOCUS
        } else {
            palette::LAYER_EDGE
        });
        let left_row = row_wheel(
            div()
                .id(SharedString::from(format!(
                    "header-{}",
                    layer.key.to_opaque_id()
                )))
                .debug_selector(move || format!("timeline-layer-{g}-{l}"))
                .flex()
                .w_full()
                .h(rems(row_height))
                .flex_none()
                .border_b_1()
                .border_color(border_color),
        )
        .child(self.layer_header(
            LayerHeader {
                position,
                context: section.kind,
                minimum,
                height: row_height,
                track_press: track_press.clone(),
            },
            layer,
            paint,
            cx,
        ));
        let lane = div()
            .relative()
            .w(rems(axis.width()))
            .h_full()
            .bg(rgb(palette::CANVAS))
            .when(
                matches!(section.kind, SectionKind::Poly | SectionKind::Nested),
                |lane| lane.child(paint.guides.background(palette::GRID_LINE, px(1.))),
            )
            .when(track, |lane| {
                lane.children((0..=axis.ticks).map(|i| {
                    // Fixed one-pixel grid lines are separators only.
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(rems(i as f32 * axis.spacing))
                        .w(px(1.))
                        .bg(rgb(palette::GRID_LINE))
                }))
            })
            .child(blank)
            .child(
                layout.measure_row(
                    layer.key.clone(),
                    layer.accepts_new_phrase,
                    self.track_addresses.contains_key(&layer.key.to_opaque_id()),
                    objects
                        .iter()
                        .zip(&lanes)
                        .filter_map(|(item, lane)| {
                            if !layer.accepts_new_phrase {
                                return None;
                            }
                            Some(BarHit {
                                target: selection::object_selection_target(item),
                                start: item.start_beat,
                                duration: item.duration_beats,
                                accepts_track: !matches!(
                                    item.kind.rsplit('.').next().unwrap_or(item.kind),
                                    "PolyObject" | "AudioFile"
                                ),
                                bounds: bounds(object_bounds(item), *lane),
                            })
                        })
                        // Waveforms participate in marquee hits. Placement
                        // rejects a drag of any selection containing a clip.
                        .chain(clips.iter().zip(&lanes[objects.len()..]).map(
                            |((clip, authored), lane)| {
                                let (start, duration) = clip_bounds(clip, *authored);
                                BarHit {
                                    target: clip.key.to_opaque_id(),
                                    start,
                                    duration,
                                    accepts_track: true,
                                    bounds: bounds((start, duration), *lane),
                                }
                            },
                        ))
                        .collect(),
                ),
            )
            // Keep every lane and marquee hit above. Only skip the absolute
            // control, preserving the original index and any copy focus owner.
            .children(objects.iter().enumerate().filter_map(|(i, item)| {
                let bounds = bounds(object_bounds(item), lanes[i]);
                if let Some((left, right)) = paint.object_window
                    && (bounds.right() < left || bounds.left() > right)
                    && !(self.track_copy_target.is_some()
                        && self.is_track_copy_target(&item.key.to_opaque_id(), cx))
                {
                    return None;
                }
                let block = self.block(
                    BarPlacement {
                        location: Location(g, l, i),
                        bounds,
                        layer: layer.accepts_new_phrase.then(|| layer.key.clone()),
                    },
                    item,
                    paint,
                    placement_enabled,
                    cx,
                );
                let block = if let Some(scope) = &scope
                    && layer.accepts_new_phrase
                {
                    self.library_drop_target(block, scope, layer.key.to_opaque_id(), cx)
                } else {
                    block
                };
                Some(match &scope {
                    Some(scope)
                        if item.target.is_some()
                            || layer.accepts_new_phrase
                            || item.can_remove_object =>
                    {
                        self.structure_menu(
                            block,
                            scope,
                            StructureMenu::Object {
                                target: selection::object_selection_target(item),
                                eligible: layer.accepts_new_phrase,
                                removable: item.target.is_some() || item.can_remove_object,
                                poly_layer: layer
                                    .accepts_new_poly_object
                                    .then(|| layer.key.to_opaque_id()),
                            },
                            cx,
                        )
                    }
                    _ => block.into_any_element(),
                })
            }))
            .children(clips.iter().enumerate().map(|(i, (clip, authored))| {
                let id = clip.key.to_opaque_id();
                let copy_focused = self.is_track_copy_target(&id, cx);
                let preview = self.audio_preview(&id);
                let clip_time = clip_bounds(clip, *authored);
                let bounds = bounds(clip_time, lanes[objects.len() + i]);
                let element = div()
                    .id(SharedString::from(id.clone()))
                    .when(copy_focused, |el| el.track_focus(&self.track_copy_focus))
                    .debug_selector(move || format!("timeline-clip-{g}-{l}-{i}"))
                    .absolute()
                    .left(bounds.left())
                    .top(bounds.top())
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .overflow_hidden()
                    .when_some(self.audio_clip_tooltip(clip, cx), |el, tip| {
                        el.tooltip(move |window, cx| crate::style::hint(tip).build(window, cx))
                    })
                    .child(self.audio_clip_bar(
                        clip,
                        clip_time,
                        preview.map_or(&clip.media, |(_, media)| media),
                        self.multi.selected(&id)
                            || copy_focused
                            || (self.placement_mode() && paint.highlighted.contains(id.as_str())),
                        cx,
                    ));
                if let Some(scope) = &scope {
                    let element = self.audio_clip_input(
                        element,
                        scope,
                        clip,
                        audio::ClipGeometry {
                            bounds: clip_time,
                            width: bounds.size.width,
                            rem: paint.rem,
                            layer: layer.key.clone(),
                            layout: layout.clone(),
                        },
                        cx,
                    );
                    self.structure_menu(element, scope, StructureMenu::TrackClip { target: id }, cx)
                } else if self.placement_mode() && self.project.read(cx).pending(cx) {
                    element
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                                if this.placement_mode()
                                    && !this.settle_timeline_draft_on_press(window, cx)
                                {
                                    cx.emit(InspectTrackClip(id.clone()));
                                }
                            }),
                        )
                        .into_any_element()
                } else {
                    element.into_any_element()
                }
            }))
            .when(
                placement_enabled && self.curves.mode == curves::ScoreMode::MultiLine,
                |el| {
                    let items = layer
                        .objects
                        .iter()
                        .map(|item| RangeItem {
                            target: item.key.to_opaque_id(),
                            start: item.start_beat,
                            duration: item.duration_beats,
                        })
                        .chain(clips.iter().map(|(clip, (start, duration))| RangeItem {
                            target: clip.key.to_opaque_id(),
                            start: *start,
                            duration: *duration,
                        }))
                        .collect();
                    let row = layer.key.to_opaque_id();
                    el.child(paint.ranges.measure(
                        AutomationRangeRow {
                            lines: self.curves.range_lines(&row),
                            layer: row,
                        },
                        items,
                    ))
                },
            )
            .children(self.curves.layer(
                &layer.key,
                axis,
                paint.curves,
                self.multi.curves(&layer.key.to_opaque_id()),
                cx,
            ))
            .children(file_marks);
        let lane = if hovers_files {
            self.track_file_hover(lane, hover_layer, axis, cx)
        } else {
            lane
        };
        let right_row = row_wheel(
            div()
                .id(SharedString::from(layer.key.to_opaque_id()))
                .flex()
                .w(rems(axis.width()))
                .h(rems(row_height))
                .flex_none()
                .border_b_1()
                .border_color(border_color),
        )
        // Children on the canvas (objects and clips) also focus the Track.
        .when_some(track_press, |row, press| press.capture(row, cx))
        .child(lane);
        (left_row, right_row)
    }

    fn wheel_zoom(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let gesture = score_wheel(event, cfg!(target_os = "macos"));
        if self.layer_resizing() || gesture != ScoreWheel::Zoom {
            if self.layer_resizing() || gesture == ScoreWheel::Height {
                cx.stop_propagation();
            }
            self.wheel_zoom = px(0.);
            return;
        }
        let delta = event.delta.pixel_delta(px(60.)).y;
        if delta == px(0.) {
            return;
        }
        cx.stop_propagation();
        // Accumulate precise trackpad motion so a single swipe doesn't zoom
        // through every step. A wheel detent always moves one step.
        if (self.wheel_zoom > px(0.)) != (delta > px(0.)) {
            self.wheel_zoom = px(0.);
        }
        self.wheel_zoom += delta;
        if event.delta.precise() && self.wheel_zoom.abs() < px(60.) {
            return;
        }
        self.wheel_zoom = px(0.);
        self.zoom_at(delta > px(0.), event.position.x, window, cx);
    }

    fn zoom_at(&mut self, increase: bool, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        // Captured previews own their coordinate system until release or cancellation.
        if !self.curve_host(window, cx)
            || self.gesture.is_some()
            || self.marker_activity.is_some()
            || self.audio_gesture.is_some()
            || self.placement.is_some()
            || self.stroke.is_some()
            || self.layer_activity.is_some()
            || self.timing_rows.drag_axis().is_some()
            || self.curves.editor.active()
            || self.multi.active()
            || self.structure_popup.is_some()
        {
            return;
        }
        let rem = window.rem_size();
        let bounds = self.scroll.bounds();
        let anchor = (x - bounds.left()).clamp(px(0.), bounds.size.width);
        let transport = self
            .project
            .read(cx)
            .transport()
            .filter(|_| self.path.is_empty());
        let pointer = transport.and_then(|t| self.player.read(cx).score_beat(t));
        let axis = |view: &Self| {
            view.axis(
                view.sections().iter().flat_map(|s| s.layers),
                transport,
                pointer,
                bounds.size.width / rem,
                view.header_width(window),
            )
        };
        let before = axis(self);
        let zoom = if increase {
            (self.zoom + 1).min(before.max_zoom_step())
        } else {
            self.zoom.saturating_sub(1)
        };
        if self.zoom == zoom {
            return;
        }
        let mut offset = self.scroll.offset();
        let beat = before.beat((anchor - offset.x) / rem);
        self.zoom = zoom;
        let after = axis(self);
        offset.x = (anchor - rem * after.x(beat)).clamp(
            (bounds.size.width - rem * after.width()).min(px(0.)),
            px(0.),
        );
        self.scroll.set_offset(offset);
        self.sync_scrolls();
        cx.notify();
    }
}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.work.renders += 1;
        }
        // Automatic reveals, zoom and edge scrolling sync immediately. Prepaint
        // also records layout clamps. Only a new horizontal delta here is manual.
        if self.sync_scrolls() {
            self.suspend_follow_for_navigation(cx);
        }
        self.invalidate_placement(window, cx);
        self.invalidate_stroke(window, cx);
        self.invalidate_file_ghost(cx);
        self.invalidate_audio_gesture(window, cx);
        self.invalidate_layer_activity(window, cx);
        self.invalidate_automation(window, cx);
        self.invalidate_curve_gesture(window, cx);
        self.invalidate_multi_line(window, cx);
        self.invalidate_tempo_drag(window, cx);
        let menu_axis = self.open_menu_axis(window, cx);
        let reveal_header = self.layer_selection.take_reveal();
        let nested = !self.path.is_empty();
        let project = self.project.read(cx);
        let transport = project.transport().filter(|_| !nested);
        let processors_editable = project.transport().is_some() && project.can_prepare_edit();
        let editable = transport.is_some() && project.can_set_range(cx);
        let marker_state = project.marker_state().filter(|_| !nested);
        let markers_visible = marker_state.is_some_and(|state| state.markers_visible);
        let viewport_rem = self.scroll.bounds().size.width / window.rem_size();
        let header = self.header_width(window);
        let invalidated = self
            .gesture
            .as_ref()
            .is_some_and(|g| !editable || !g.space.matches(window.rem_size(), header));
        if invalidated {
            self.gesture = None;
        }
        let marker_invalidated = self
            .marker_activity
            .as_ref()
            .is_some_and(|g| !editable || !g.matches_layout(window.rem_size(), header));
        if marker_invalidated {
            self.marker_activity = None;
        }
        let start = transport.map(|t| t.patch.range.start);
        let reveal = start.filter(|_| self.last_start != start);
        let cue = start.filter(|_| self.reveal_range_start);
        let viewport_ready = viewport_rem > 0.;
        let can_reveal = self.gesture.is_none()
            && self.audio_gesture.is_none()
            && self.marker_activity.is_none()
            && self.timing_rows.drag_axis().is_none()
            && self.placement.is_none()
            && self.stroke.is_none()
            && self.layer_activity.is_none()
            && !self.curves.editor.active()
            && !self.multi.active()
            && menu_axis.is_none()
            && viewport_ready;
        if can_reveal {
            self.reveal_range_start = false;
        }
        if reveal.is_none() || viewport_ready {
            self.last_start = start;
        }
        let mut breadcrumbs = Vec::with_capacity(self.path.len());
        self.painted_audition = self.player.read(cx).standalone_audition();
        let sections = self.sections_with_path(|object| {
            breadcrumbs.push((object.key.to_opaque_id(), object.name.clone()));
        });
        let pointer = transport.and_then(|t| self.player.read(cx).score_beat(t));
        let axis = self
            .gesture
            .as_ref()
            .map(|g| g.space.axis)
            .or_else(|| self.timing_rows.drag_axis())
            .or(self
                .marker_activity
                .as_ref()
                .and_then(MarkerActivity::drag_axis))
            .or_else(|| self.audio_gesture.as_ref().map(audio::ClipGesture::axis))
            .or_else(|| self.placement_axis())
            .or_else(|| self.stroke.as_ref().map(|stroke| stroke.space.axis))
            .or_else(|| self.multi.axis())
            .or(menu_axis)
            .unwrap_or_else(|| {
                self.axis(
                    sections.iter().flat_map(|s| s.layers),
                    transport,
                    pointer,
                    viewport_rem,
                    header,
                )
            });
        let ruler_top = self.timing_rows.height() + if markers_visible { RULER_HEIGHT } else { 0. };
        let playhead = transport.map(|_| playhead::Layout {
            axis,
            ruler_top,
            rem: window.rem_size(),
            stationary: can_reveal
                && self.automation_quiet_for_follow()
                && self.file_ghost.is_none()
                && self.file_length.is_none()
                && pointer.is_none_or(|beat| beat < axis.ruler_horizon),
        });
        let secondary = transport.is_some_and(Transport::secondary_ruler_enabled);
        if can_reveal
            && self.automation_quiet_for_follow()
            && let Some(beat) = cue.or(pointer.filter(|_| self.follow_playhead)).or(reveal)
        {
            self.follow(axis, beat, window.rem_size());
        }
        let layout = ScoreLayout::default();
        let key_layout = layout.clone();
        let curves = Rc::new(CurveFrame::new(project.transport(), &self.scroll));
        let ranges = RangeLayout::default();
        let selection = Rc::from(project.score_selection());
        // Highlight the menu's target without changing the accepted selection.
        let highlighted = self
            .structure_popup
            .as_ref()
            .filter(|menu| !menu.targets.is_empty())
            .map_or(project.score_selection(), |menu| menu.targets.as_slice())
            .iter()
            .map(String::as_str)
            .collect();
        // Nested placement gestures also use the project snap at their local scale.
        let guides = Rc::new(guides::Guides::new(
            axis,
            project.transport(),
            #[cfg(test)]
            self.guide_probe.clone(),
        ));
        // Sample after follow/reveal. Allow half a viewport either side for
        // scrolling and partial bars. Keep gesture and popup owners mounted.
        let scroll_x = self.scroll.offset().x;
        let object_window = (viewport_ready
            && self.placement.is_none()
            && !self.multi.active()
            && menu_axis.is_none())
        .then(|| {
            let width = self.scroll.bounds().size.width;
            (-scroll_x - width * 0.5, -scroll_x + width * 1.5)
        });
        let paint = ScorePaint {
            object_window,
            guides: &guides,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx),
            axis,
            rem: window.rem_size(),
            layout: &layout,
            selection: &selection,
            highlighted: &highlighted,
            curves: &curves,
            ranges: &ranges,
        };
        let mut arrivals = HashMap::<_, Vec<_>>::new();
        if self.placement.is_some() {
            for layer in sections.iter().flat_map(|s| s.layers) {
                for item in &layer.objects {
                    if let Some(destination) =
                        self.placement_layer(item).filter(|d| **d != layer.key)
                    {
                        arrivals.entry(destination).or_default().push(item);
                    }
                }
            }
        }
        let mut left_header = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .bg(rgb(palette::SURFACE))
            .when_some(transport, |el, transport| {
                el.child(self.score_timing_labels(
                    transport,
                    axis.header < crate::style::rem_value(140.),
                    editable,
                    cx,
                ))
            })
            .when(marker_state.is_some() && markers_visible, |el| {
                el.child(self.marker_row_label())
            })
            .child(self.time_row_label(transport, false, cx));
        if secondary {
            left_header = left_header.child(self.time_row_label(transport, true, cx));
        }

        let mut right_header = div()
            .on_scroll(cx.listener(Self::wheel_zoom))
            .relative()
            .w(rems(axis.width()))
            .flex()
            .flex_col()
            .flex_none()
            .when_some(transport, |el, transport| {
                el.child(self.score_timing_tracks(axis, transport, &guides, editable, cx))
            })
            .when_some(marker_state.filter(|_| markers_visible), |el, state| {
                el.child(self.marker_row(axis, state, processors_editable, cx))
            })
            .child(self.time_row_track(
                axis,
                transport,
                false,
                transport.is_some() && project.can_prepare_edit(),
                cx,
            ));
        if secondary {
            right_header =
                right_header.child(self.time_row_track(axis, transport, true, false, cx));
        }
        if let Some(t) = transport {
            right_header = right_header.children(self.header_overlay(axis, t, ruler_top));
        }

        let mut left_body = div()
            .on_scroll(cx.listener(Self::wheel_zoom))
            .w_full()
            .min_h_full()
            .flex()
            .flex_col()
            .flex_none();
        let mut body = div()
            .on_scroll(cx.listener(Self::wheel_zoom))
            .relative()
            .w(rems(axis.width()))
            .min_h_full()
            .flex()
            .flex_col()
            .flex_none();
        for (g, section) in sections.iter().enumerate() {
            let label = section.kind.label();
            let show_group = sections.len() > 1
                || match section.kind {
                    SectionKind::Nested => false,
                    SectionKind::Poly => {
                        let has_processors = !nested
                            && self.groups.get(g).is_some_and(|group| {
                                project.history().is_some_and(|history| {
                                    history
                                        .document()
                                        .note_processor_count(
                                            &blue_data::project::NoteProcessorTarget::Group {
                                                target: group.key.to_opaque_id(),
                                            },
                                        )
                                        .is_ok_and(|count| count > 0)
                                })
                            });
                        has_processors
                            || !matches!(section.name, "" | "Score" | "SoundObject Layer Group")
                    }
                    _ => true,
                };
            let mut left_group = div()
                .id(("header-group", g))
                .w_full()
                .when(show_group, |el| {
                    el.child(
                        div()
                            .debug_selector(move || format!("timeline-group-banner-{g}"))
                            .h(rems(ROW))
                            .flex_none()
                            .bg(rgb(palette::SURFACE))
                            .blue_text(TextRole::Callout)
                            .line_height(rems(ROW))
                            .px_2()
                            .truncate()
                            .text_color(rgb(palette::LAYER_TEXT))
                            .child(if section.name.is_empty() {
                                label.to_owned()
                            } else {
                                format!("{label}  ·  {}", section.name)
                            }),
                    )
                });
            let mut right_group =
                div()
                    .id(("group", g))
                    .w(rems(axis.width()))
                    .when(show_group, |el| {
                        el.child(
                            div()
                                .h(rems(ROW))
                                .w(rems(axis.width()))
                                .flex_none()
                                .bg(rgb(palette::SURFACE)),
                        )
                    });
            if section.kind == SectionKind::Unsupported {
                left_body = left_body.child(left_group);
                body = body.child(right_group);
                continue;
            }
            for (l, layer) in section.layers.iter().enumerate() {
                let objects = layer
                    .objects
                    .iter()
                    .filter(|_| section.kind != SectionKind::Patterns)
                    .filter(|item| self.placement_layer(item).is_none_or(|d| *d == layer.key))
                    .chain(arrivals.get(&layer.key).into_iter().flatten().copied())
                    .collect();
                let (left_row, right_row) =
                    self.layer(LayerPosition(g, l), layer, section, objects, &paint, cx);
                left_group = left_group.child(left_row);
                right_group = right_group.child(right_row);
            }
            if !nested || section.placement_enabled {
                let (header, canvas) = self.group_spacers(
                    g,
                    section.layers.len(),
                    !nested && processors_editable,
                    &paint,
                    cx,
                );
                left_group = left_group.child(header);
                right_group = right_group.child(canvas);
            }
            left_body = left_body.child(left_group);
            body = body.child(right_group);
        }
        // A shrinking preview must not clamp the scroll offset before
        // release. Keep its original extent until the change is accepted.
        let spacer = self.resize_spacer_height();
        if spacer > 0. {
            left_body = left_body.child(div().h(rems(spacer)).flex_none());
            body = body.child(div().h(rems(spacer)).flex_none());
        }
        if let Some(t) = transport {
            body = body.relative().children(self.score_overlay(axis, t));
        }
        body = body
            .child(
                self.background_input(
                    div()
                        .id("timeline-blank")
                        .debug_selector(|| "timeline-blank".into())
                        .flex_1(),
                    axis,
                    None,
                    &layout,
                    cx,
                ),
            )
            .children(self.marquee_overlay())
            .children(self.multi_surface(ranges, axis, cx));
        let marker_controls = marker_state.map(|state| self.marker_controls(state, editable, cx));
        if invalidated || marker_invalidated {
            cx.notify();
        }
        let empty = sections.is_empty();
        self.playhead = playhead;
        self.zoom = self.zoom.min(axis.max_zoom_step());
        let timeline = cx.weak_entity();
        let scroll = self.scroll.clone();
        let left_scroll = self.left_scroll.clone();
        let header_scroll = self.header_scroll.clone();
        let synced_scroll = self.synced_scroll.clone();
        let left_pane = div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::LAYER_HEADER))
            .child(left_header)
            .child(
                div()
                    .id("timeline-left-scroll")
                    .track_focus(&self.layer_focus)
                    .on_key_down(cx.listener(Self::layer_shortcut))
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.left_scroll)
                    .child(left_body),
            );
        use gpui_kit::base::ElementExt;
        let playhead_clip = self.playhead_clip.clone();
        let right_pane = div()
            .on_prepaint(move |bounds, window, _| {
                playhead_clip.set(bounds.intersect(&window.content_mask().bounds));
            })
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .id("timeline-header-scroll")
                    .debug_selector(|| "timeline-header-scroll".into())
                    .flex_none()
                    .w_full()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.header_scroll)
                    .child(right_header),
            )
            .child(
                div()
                    .id("timeline-scroll")
                    .map(|canvas| self.audition_capture(canvas, cx))
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .child(body)
                    .child(self.placement_pointer_events(cx))
                    .child(self.audio_pointer_events(cx))
                    .child(self.layer_resize_events(cx))
                    .child(
                        canvas(
                            move |_, window, cx| {
                                // ScrollHandle learns the viewport and clamps offset in prepaint.
                                let measured = scroll.bounds().size.width / window.rem_size();
                                if let Some(bounds) = reveal_header
                                    .as_ref()
                                    .and_then(|key| layout.layer_bounds(key))
                                {
                                    layer_selection::reveal_header(&scroll, bounds);
                                }
                                let clamped = scroll.offset();
                                let drift = left_scroll.offset().y != clamped.y
                                    || header_scroll.offset().x != clamped.x;
                                if drift {
                                    left_scroll.set_offset(point(px(0.), clamped.y));
                                    header_scroll.set_offset(point(clamped.x, px(0.)));
                                }
                                synced_scroll.set(clamped);
                                // A narrower axis can clamp both scrollers together,
                                // leaving no drift but a different set of visible bars.
                                if (measured > 0. && measured != viewport_rem)
                                    || drift
                                    || (object_window.is_some() && clamped.x != scroll_x)
                                {
                                    cx.defer(move |cx| {
                                        let _ = timeline.update(cx, |_, cx| cx.notify());
                                    });
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size(px(0.)),
                    ),
            );
        div()
            .child(div().absolute().track_focus(&self.stroke_focus))
            .track_focus(&self.placement_focus)
            .on_key_down(cx.listener(move |s, event, w, cx| {
                if s.stroke_focus.is_focused(w) {
                    s.pattern_shortcut(event, &key_layout, axis, w, cx);
                } else {
                    s.score_shortcut(event, w, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette::CANVAS))
            .child(
                div()
                    .id("score-toolbar")
                    .debug_selector(|| "score-toolbar".into())
                    .overflow_x_scroll()
                    .track_scroll(&self.toolbar_scroll)
                    // Reveal tab stops without overlaying a scrollbar on the controls.
                    .map(|toolbar| {
                        gpui_kit::base::Scrollbar::bind_scroll_parent(
                            toolbar,
                            Rc::new(self.toolbar_scroll.clone()),
                            gpui_kit::base::ScrollbarAxis::Horizontal,
                        )
                    })
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(unit(28.))
                    .blue_text(TextRole::Callout)
                    .bg(rgb(palette::SURFACE))
                    .border_b_1()
                    .border_color(rgba(palette::DIVIDER))
                    .when(nested, |el| {
                        el.child(
                            div().debug_selector(|| "timeline-back".into()).child(
                                Button::new("timeline-back")
                                    .blue_label("Back")
                                    .ghost()
                                    .compact()
                                    .h(unit(22.))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        cx.emit(Navigate::Ancestor(
                                            this.path.len().saturating_sub(1),
                                        ))
                                    })),
                            ),
                        )
                    })
                    // Only the breadcrumb may truncate. A narrow dock scrolls
                    // the complete toolbar so every mode remains reachable.
                    .child(self.mode_button_group(cx))
                    .child(
                        self.processor_breadcrumb(breadcrumbs, processors_editable, cx)
                            .pl(unit(4.)),
                    )
                    .children(marker_controls),
            )
            .when(empty, |el| {
                el.child(div().p_3().child("This score has no layer groups."))
            })
            .child(self.split.container(left_pane, right_pane, cx, axis.header))
            .child(self.curves.overlay(curves, cx))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::zoom_score;

#[cfg(test)]
mod follow_tests {
    use super::{Arc, score_follow_change};

    #[test]
    fn startup_confirmation_is_once_per_score_run_and_end_restores_saved_follow() {
        let mut current = None;
        let run = Arc::default();
        let attempt = |confirmed| Some((Arc::clone(&run), confirmed));
        assert_eq!(
            score_follow_change(&mut current, attempt(false), (false, true)),
            None
        );
        assert_eq!(score_follow_change(&mut current, None, (false, true)), None);
        assert_eq!(
            score_follow_change(&mut current, attempt(true), (false, true)),
            Some(true)
        );
        // A loop gap or another update in the same run cannot reapply the rule.
        assert_eq!(
            score_follow_change(&mut current, attempt(false), (false, true)),
            None
        );
        assert_eq!(
            score_follow_change(&mut current, attempt(true), (false, true)),
            None
        );
        assert_eq!(
            score_follow_change(&mut current, None, (false, true)),
            Some(false)
        );
        assert_eq!(score_follow_change(&mut current, None, (false, true)), None);
        // A Score can leave and rejoin the same parked audio session.
        assert_eq!(
            score_follow_change(&mut current, attempt(true), (false, false)),
            Some(false)
        );
    }

    #[test]
    fn rapid_replacement_restores_saved_follow_while_new_run_is_pending() {
        let mut current = Some(Arc::default());
        let next = Arc::default();
        assert_eq!(
            score_follow_change(
                &mut current,
                Some((Arc::clone(&next), false)),
                (false, true)
            ),
            Some(false)
        );
        assert!(current.is_none());
        assert_eq!(
            score_follow_change(&mut current, Some((next, true)), (true, false)),
            Some(true)
        );
    }
}
