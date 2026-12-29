//! App-wide window bounds, display state, and internal split locations
//! persisted in `window-layout.json` (`version: 1`), plus session-only bounds
//! for floating editor windows.
pub(crate) mod bounds;
pub(crate) mod storage;
#[cfg(test)]
mod tests;

use bounds::WindowEntry;
use gpui_kit::{App, Bounds, Global, Pixels, Size};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) const VERSION: u8 = 1;
pub(crate) const FILENAME: &str = "window-layout.json";
const MIN_EXTENT: f32 = 1.;
const MAX_EXTENT: f32 = 65_536.;
const MIN_INSET: f32 = -1.;
const MAX_INSET: f32 = 512.;
const MAX_DISPLAY_ID_LEN: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum WindowKey {
    Main,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SplitKey {
    ScoreMain,
    OrchestraOuterH,
    OrchestraOuterV,
    UdoWorkspaceOuter,
    BsbInterfaceProperties,
    PianoRollFieldEditor,
    SoundFontViewerTablesH,
    SoundFontViewerTablesV,
    PatternObjectLayers,
    PatternObjectScore,
    LineObjectLines,
    ZakLineObjectLines,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DualAxis {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) horizontal: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) vertical: Option<f32>,
}

impl DualAxis {
    fn is_empty(&self) -> bool {
        self.horizontal.is_none() && self.vertical.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Windows {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) main: Option<WindowEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) settings: Option<WindowEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Splits {
    #[serde(
        rename = "score.main",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) score_main: Option<f32>,
    #[serde(
        rename = "orchestra.outer",
        default,
        skip_serializing_if = "DualAxis::is_empty"
    )]
    pub(crate) orchestra_outer: DualAxis,
    #[serde(
        rename = "udo.workspace.outer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) udo_workspace_outer: Option<f32>,
    #[serde(
        rename = "bsb.interface.properties",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) bsb_interface_properties: Option<f32>,
    #[serde(
        rename = "piano-roll.field-editor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) piano_roll_field_editor: Option<f32>,
    #[serde(
        rename = "soundfont-viewer.tables",
        default,
        skip_serializing_if = "DualAxis::is_empty"
    )]
    pub(crate) soundfont_viewer_tables: DualAxis,
    #[serde(
        rename = "pattern-object.layers",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) pattern_object_layers: Option<f32>,
    #[serde(
        rename = "pattern-object.score",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) pattern_object_score: Option<f32>,
    #[serde(
        rename = "line-object.lines",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) line_object_lines: Option<f32>,
    #[serde(
        rename = "zak-line-object.lines",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub(crate) zak_line_object_lines: Option<f32>,
}

impl Splits {
    pub(crate) fn get(&self, key: SplitKey) -> Option<f32> {
        match key {
            SplitKey::ScoreMain => self.score_main,
            SplitKey::OrchestraOuterH => self.orchestra_outer.horizontal,
            SplitKey::OrchestraOuterV => self.orchestra_outer.vertical,
            SplitKey::UdoWorkspaceOuter => self.udo_workspace_outer,
            SplitKey::BsbInterfaceProperties => self.bsb_interface_properties,
            SplitKey::PianoRollFieldEditor => self.piano_roll_field_editor,
            SplitKey::SoundFontViewerTablesH => self.soundfont_viewer_tables.horizontal,
            SplitKey::SoundFontViewerTablesV => self.soundfont_viewer_tables.vertical,
            SplitKey::PatternObjectLayers => self.pattern_object_layers,
            SplitKey::PatternObjectScore => self.pattern_object_score,
            SplitKey::LineObjectLines => self.line_object_lines,
            SplitKey::ZakLineObjectLines => self.zak_line_object_lines,
        }
    }

    pub(crate) fn set(&mut self, key: SplitKey, value: Option<f32>) {
        match key {
            SplitKey::ScoreMain => self.score_main = value,
            SplitKey::OrchestraOuterH => self.orchestra_outer.horizontal = value,
            SplitKey::OrchestraOuterV => self.orchestra_outer.vertical = value,
            SplitKey::UdoWorkspaceOuter => self.udo_workspace_outer = value,
            SplitKey::BsbInterfaceProperties => self.bsb_interface_properties = value,
            SplitKey::PianoRollFieldEditor => self.piano_roll_field_editor = value,
            SplitKey::SoundFontViewerTablesH => self.soundfont_viewer_tables.horizontal = value,
            SplitKey::SoundFontViewerTablesV => self.soundfont_viewer_tables.vertical = value,
            SplitKey::PatternObjectLayers => self.pattern_object_layers = value,
            SplitKey::PatternObjectScore => self.pattern_object_score = value,
            SplitKey::LineObjectLines => self.line_object_lines = value,
            SplitKey::ZakLineObjectLines => self.zak_line_object_lines = value,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    pub(crate) version: u8,
    #[serde(default)]
    legacy_score_consumed: bool,
    #[serde(default)]
    pub(crate) windows: Windows,
    #[serde(default)]
    pub(crate) splits: Splits,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            version: VERSION,
            legacy_score_consumed: false,
            windows: Windows::default(),
            splits: Splits::default(),
        }
    }
}

pub(crate) fn valid_extent(value: f32) -> bool {
    value.is_finite() && (MIN_EXTENT..=MAX_EXTENT).contains(&value)
}

fn validate_extent(value: Option<&serde_json::Value>) -> Option<f32> {
    let number = value?.as_f64()? as f32;
    valid_extent(number).then_some(number)
}

fn validate_dual_axis(value: Option<&serde_json::Value>) -> DualAxis {
    let Some(map) = value.and_then(serde_json::Value::as_object) else {
        return DualAxis::default();
    };
    DualAxis {
        horizontal: validate_extent(map.get("horizontal")),
        vertical: validate_extent(map.get("vertical")),
    }
}

pub(crate) fn valid_window_entry(entry: &WindowEntry) -> bool {
    let [x, y, w, h] = entry.bounds;
    [x, y, w, h].iter().all(|v| v.is_finite())
        && (MIN_EXTENT..=MAX_EXTENT).contains(&w)
        && (MIN_EXTENT..=MAX_EXTENT).contains(&h)
        && entry
            .inset
            .iter()
            .all(|v| v.is_finite() && (MIN_INSET..=MAX_INSET).contains(v))
        && entry
            .display
            .as_ref()
            .is_none_or(|d| d.len() <= MAX_DISPLAY_ID_LEN)
}

fn validate_window_entry(value: Option<&serde_json::Value>) -> Option<WindowEntry> {
    let value = value?;
    let entry: WindowEntry = serde_json::from_value(value.clone()).ok()?;
    valid_window_entry(&entry).then_some(entry)
}

/// Parse `window-layout.json`, rejecting malformed JSON or unsupported
/// versions while dropping individual invalid entries and preserving valid
/// sibling windows and splits.
pub(crate) fn parse_snapshot(bytes: &[u8]) -> Option<Snapshot> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let object = value.as_object()?;
    if object.get("version").and_then(serde_json::Value::as_u64) != Some(u64::from(VERSION)) {
        return None;
    }
    for key in object.keys() {
        if !matches!(
            key.as_str(),
            "version" | "windows" | "splits" | "legacy_score_consumed"
        ) {
            return None;
        }
    }
    let windows = match object.get("windows").and_then(serde_json::Value::as_object) {
        Some(map) => Windows {
            main: validate_window_entry(map.get("main")),
            settings: validate_window_entry(map.get("settings")),
        },
        None => Windows::default(),
    };
    let splits = match object.get("splits").and_then(serde_json::Value::as_object) {
        Some(map) => Splits {
            score_main: validate_extent(map.get("score.main")),
            orchestra_outer: validate_dual_axis(map.get("orchestra.outer")),
            udo_workspace_outer: validate_extent(map.get("udo.workspace.outer")),
            bsb_interface_properties: validate_extent(map.get("bsb.interface.properties")),
            piano_roll_field_editor: validate_extent(map.get("piano-roll.field-editor")),
            soundfont_viewer_tables: validate_dual_axis(map.get("soundfont-viewer.tables")),
            pattern_object_layers: validate_extent(map.get("pattern-object.layers")),
            pattern_object_score: validate_extent(map.get("pattern-object.score")),
            line_object_lines: validate_extent(map.get("line-object.lines")),
            zak_line_object_lines: validate_extent(map.get("zak-line-object.lines")),
        },
        None => Splits::default(),
    };
    Some(Snapshot {
        version: VERSION,
        legacy_score_consumed: object
            .get("legacy_score_consumed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or_default(),
        windows,
        splits,
    })
}

/// Global counter bumped on every `ResetLayout` broadcast so every open
/// workbench, Settings, and editor window resets live state immediately.
#[derive(Default)]
pub(crate) struct ResetRevision(pub(crate) u64);
impl Global for ResetRevision {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SessionEditorKind {
    EffectInterface,
    TrackInstrument,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SessionEditorBounds {
    pub(crate) outer: [f32; 4],
    pub(crate) inset: [f32; 2],
    pub(crate) display: Option<String>,
}

#[derive(Default)]
struct SessionBoundsStore {
    entries: BTreeMap<(u64, SessionEditorKind, String), SessionEditorBounds>,
}
impl Global for SessionBoundsStore {}

/// In-memory session-only per-target bounds for floating editor windows.
pub(crate) fn session_editor_bounds(
    session_id: u64,
    kind: SessionEditorKind,
    target_id: &str,
    cx: &App,
) -> Option<SessionEditorBounds> {
    cx.try_global::<SessionBoundsStore>()?
        .entries
        .get(&(session_id, kind, target_id.to_owned()))
        .cloned()
}

pub(crate) fn set_session_editor_bounds(
    session_id: u64,
    kind: SessionEditorKind,
    target_id: String,
    bounds: SessionEditorBounds,
    cx: &mut App,
) {
    if !bounds::valid(bounds.outer) {
        return;
    }
    cx.default_global::<SessionBoundsStore>()
        .entries
        .insert((session_id, kind, target_id), bounds);
}

pub(crate) fn clear_session_editor_target(
    session_id: u64,
    kind: SessionEditorKind,
    target_id: &str,
    cx: &mut App,
) {
    if cx.has_global::<SessionBoundsStore>() {
        cx.global_mut::<SessionBoundsStore>().entries.remove(&(
            session_id,
            kind,
            target_id.to_owned(),
        ));
    }
}

pub(crate) fn session_editor_targets(
    session_id: u64,
    kind: SessionEditorKind,
    cx: &App,
) -> Vec<String> {
    cx.try_global::<SessionBoundsStore>()
        .map(|store| {
            store
                .entries
                .keys()
                .filter(|(id, k, _)| *id == session_id && *k == kind)
                .map(|(_, _, target)| target.clone())
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn retain_session_editor_targets(
    session_id: u64,
    kind: SessionEditorKind,
    mut keep: impl FnMut(&str) -> bool,
    cx: &mut App,
) {
    if cx.has_global::<SessionBoundsStore>() {
        cx.global_mut::<SessionBoundsStore>()
            .entries
            .retain(|(id, k, target), _| *id != session_id || *k != kind || keep(target));
    }
}

pub(crate) fn has_session_editor_bounds(
    session_id: u64,
    kind: SessionEditorKind,
    cx: &App,
) -> bool {
    cx.try_global::<SessionBoundsStore>().is_some_and(|store| {
        store
            .entries
            .keys()
            .any(|(id, k, _)| *id == session_id && *k == kind)
    })
}

pub(crate) fn clear_session_editor_bounds(session_id: u64, cx: &mut App) {
    if cx.has_global::<SessionBoundsStore>() {
        cx.global_mut::<SessionBoundsStore>()
            .entries
            .retain(|(id, _, _), _| *id != session_id);
    }
}

pub(crate) fn clear_all_session_editor_bounds(cx: &mut App) {
    if cx.has_global::<SessionBoundsStore>() {
        cx.global_mut::<SessionBoundsStore>().entries.clear();
    }
}

pub(crate) fn install(cx: &mut App) {
    storage::install(cx, crate::zoom::preferences::config_dir());
}

pub(crate) fn reset_revision(cx: &App) -> u64 {
    cx.try_global::<ResetRevision>().map_or(0, |r| r.0)
}

pub(crate) fn storage_revision(cx: &App) -> u64 {
    storage::revision(cx)
}

pub(crate) fn window_entry(key: WindowKey, cx: &App) -> Option<WindowEntry> {
    let snapshot = storage::snapshot(cx)?;
    match key {
        WindowKey::Main => snapshot.windows.main,
        WindowKey::Settings => snapshot.windows.settings,
    }
}

pub(crate) fn save_window_entry(
    key: WindowKey,
    entry: WindowEntry,
    expected_revision: Option<u64>,
    cx: &mut App,
) -> Option<u64> {
    if !valid_window_entry(&entry) {
        return None;
    }
    storage::update(expected_revision, cx, |snapshot| match key {
        WindowKey::Main => snapshot.windows.main = Some(entry),
        WindowKey::Settings => snapshot.windows.settings = Some(entry),
    })
}

pub(crate) fn split(key: SplitKey, cx: &App) -> Option<f32> {
    storage::snapshot(cx)?.splits.get(key)
}

pub(crate) fn save_split(key: SplitKey, value: Option<f32>, cx: &mut App) {
    if let Some(value) = value
        && !valid_extent(value)
    {
        return;
    }
    storage::update(None, cx, |snapshot| {
        snapshot.splits.set(key, value);
    });
}

/// Apply the one-time fallback from `workbench-project.json`'s legacy
/// `score_header_width` into `window-layout.json`'s `score.main` when
/// `window-layout.json` does not already have a `score.main` entry.
pub(crate) fn seed_score_main_from_legacy(width: f32, cx: &mut App) {
    if !valid_extent(width) || !storage::enabled(cx) {
        return;
    }
    if split(SplitKey::ScoreMain, cx).is_some() {
        return;
    }
    storage::update(None, cx, |snapshot| {
        if !snapshot.legacy_score_consumed && snapshot.splits.score_main.is_none() {
            snapshot.legacy_score_consumed = true;
            snapshot.splits.score_main = Some(width);
        }
    });
}

/// Reset all persisted window bounds and split locations, clear all session
/// editor bounds, advance revision counters so stale writes from inactive
/// windows are ignored, and notify every observer of `ResetRevision`.
pub(crate) fn reset_all(cx: &mut App) {
    clear_all_session_editor_bounds(cx);
    storage::reset(cx);
    let next = reset_revision(cx) + 1;
    cx.set_global(ResetRevision(next));
}

/// Native unzoom and resize notifications can arrive after the reset action.
/// Keep them out of preferences until the window has reached normal size.
#[derive(Default)]
pub(crate) struct ResetResize {
    pending: Option<(Size<Pixels>, std::time::Instant)>,
    waiting_for_normal: bool,
    unzoom_requested: bool,
}

impl ResetResize {
    pub(crate) fn start(
        &mut self,
        mut size: Size<Pixels>,
        window: &mut gpui_kit::Window,
        cx: &App,
    ) {
        if let Some(display) = window.display(cx) {
            let area = display.visible_bounds().size;
            size.width = size.width.min(area.width);
            size.height = size.height.min(area.height);
        }
        self.unzoom_requested = false;
        let now = std::time::Instant::now();
        self.pending = Some((size, now));
        self.waiting_for_normal = window.is_fullscreen() || window.is_maximized();
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        } else if !self.waiting_for_normal {
            window.resize(size);
        }
        self.observing(window);
    }

    pub(crate) fn observing(&mut self, window: &mut gpui_kit::Window) -> bool {
        let Some((size, started)) = self.pending else {
            return false;
        };
        // A window manager may refuse the requested dimensions. Do not
        // block subsequent manual changes indefinitely in that case.
        if started.elapsed() > std::time::Duration::from_secs(2) {
            self.pending = None;
            return false;
        }
        if window.is_fullscreen() {
            return true;
        }
        if window.is_maximized() {
            if self.waiting_for_normal && !self.unzoom_requested {
                self.unzoom_requested = true;
                window.zoom_window();
            }
            return true;
        }
        if self.waiting_for_normal {
            self.waiting_for_normal = false;
            window.resize(size);
        }
        let actual = window.viewport_size();
        if f32::from(actual.width - size.width).abs() <= 1.
            && f32::from(actual.height - size.height).abs() <= 1.
        {
            self.pending = None;
        }
        true
    }
}

/// Tracks a top-level window's normal bounds and display state, saves changes
/// through `window-layout.json` with stale-write revision guards, and resets
/// the window back to its default size and windowed state on `ResetRevision`.
pub(crate) struct TopLevelTracker {
    key: WindowKey,
    default_size: [f32; 2],
    geometry: bounds::Geometry,
    revision: u64,
    reset_rev: u64,
    reset_resize: ResetResize,
}

impl TopLevelTracker {
    pub(crate) fn new(
        key: WindowKey,
        default_size: [f32; 2],
        min_size: [f32; 2],
        window: &gpui_kit::Window,
        cx: &App,
    ) -> Self {
        let mut geometry = bounds::Geometry::with_min(
            window,
            Some(gpui_kit::size(
                gpui_kit::px(default_size[0]),
                gpui_kit::px(default_size[1]),
            )),
            min_size,
            cx,
        );
        if let Some(entry) = window_entry(key, cx) {
            geometry.seed(&entry);
        }
        let revision = storage::window_revision(key, cx);
        let reset_rev = reset_revision(cx);
        Self {
            key,
            default_size,
            geometry,
            revision,
            reset_rev,
            reset_resize: ResetResize::default(),
        }
    }

    pub(crate) fn on_geometry_changed(&mut self, window: &mut gpui_kit::Window, cx: &mut App) {
        if reset_revision(cx) != self.reset_rev {
            return;
        }
        if self.reset_resize.observing(window) {
            self.geometry.refresh(window, cx);
            return;
        }
        if !self.geometry.refresh(window, cx) || !self.geometry.has_valid_normal() {
            return;
        }
        if !storage::enabled(cx) {
            return;
        }
        let current_rev = storage_revision(cx);
        if storage::window_revision(self.key, cx) != self.revision && !window.is_window_active() {
            return;
        }
        if let Some(entry) = entry_from_geometry(&self.geometry)
            && save_window_entry(self.key, entry, Some(current_rev), cx).is_some()
        {
            self.revision = storage::window_revision(self.key, cx);
        }
    }

    pub(crate) fn on_reset(&mut self, window: &mut gpui_kit::Window, cx: &mut App) {
        let current_reset = reset_revision(cx);
        if current_reset == self.reset_rev {
            return;
        }
        self.reset_rev = current_reset;
        self.revision = storage::window_revision(self.key, cx);
        let size = gpui_kit::size(
            gpui_kit::px(self.default_size[0]),
            gpui_kit::px(self.default_size[1]),
        );
        self.reset_resize.start(size, window, cx);
        self.geometry.refresh(window, cx);
    }
}

/// Bind `observe_window_bounds`, `observe_window_display`, and
/// `observe_global::<ResetRevision>` for a view owning a `TopLevelTracker`.
#[macro_export]
macro_rules! observe_top_level_window {
    ($window:expr, $cx:expr, $field:ident) => {{
        let bounds_sub = $cx.observe_window_bounds($window, |this, window, cx| {
            this.$field.on_geometry_changed(window, cx);
        });
        let display_sub = $cx.observe_window_display($window, |this, window, cx| {
            this.$field.on_geometry_changed(window, cx);
        });
        let reset_sub = $cx.observe_global_in::<$crate::window_layout::ResetRevision>(
            $window,
            |this, window, cx| {
                this.$field.on_reset(window, cx);
            },
        );
        vec![bounds_sub, display_sub, reset_sub]
    }};
}

/// Helper to build a default `WindowEntry` from current bounds.
pub(crate) fn entry_from_geometry(geometry: &bounds::Geometry) -> Option<WindowEntry> {
    let entry = WindowEntry {
        bounds: geometry.outer,
        inset: geometry.inset,
        display: geometry.display.clone(),
        display_state: geometry.display_state,
    };
    valid_window_entry(&entry).then_some(entry)
}

pub(crate) fn restore_session_editor_bounds(
    saved: &SessionEditorBounds,
    default_size: Size<Pixels>,
    min_size: [f32; 2],
    cx: &App,
) -> (Bounds<Pixels>, Option<gpui_kit::DisplayId>) {
    bounds::restore_with(
        saved.outer,
        saved.display.as_deref(),
        saved.inset,
        [default_size.width.into(), default_size.height.into()],
        min_size,
        cx,
    )
}
