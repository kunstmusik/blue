//! Shared multi-display bounds recovery, macOS outer/client inset handling,
//! and display-state helpers reused by top-level windows, floating dock
//! frames, and session editor windows.
use gpui_kit::{App, Bounds, DisplayId, Pixels, Size, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_MAIN_SIZE: [f32; 2] = [1200., 800.];
pub(crate) const MIN_MAIN_SIZE: [f32; 2] = [480., 360.];
pub(crate) const DEFAULT_SETTINGS_SIZE: [f32; 2] = [800., 600.];
pub(crate) const MIN_SETTINGS_SIZE: [f32; 2] = [440., 320.];
pub(crate) const DEFAULT_FRAME_SIZE: [f32; 2] = [760., 248.];
pub(crate) const MIN_FRAME_SIZE: [f32; 2] = [160., 160.];

/// Persisted display state. Minimized is intentionally excluded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DisplayState {
    #[default]
    Normal,
    Maximized,
    Fullscreen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WindowEntry {
    pub(crate) bounds: [f32; 4],
    pub(crate) inset: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) display: Option<String>,
    #[serde(default)]
    pub(crate) display_state: DisplayState,
}

pub(crate) struct Geometry {
    pub(crate) outer: [f32; 4],
    pub(crate) display: Option<String>,
    pub(crate) inset: [f32; 2],
    pub(crate) display_state: DisplayState,
    rounding: [f32; 2],
    min_size: [f32; 2],
    has_normal: bool,
}

impl Geometry {
    pub(crate) fn new(window: &Window, requested: Option<Size<Pixels>>, cx: &App) -> Self {
        Self::with_min(window, requested, MIN_FRAME_SIZE, cx)
    }

    pub(crate) fn with_min(
        window: &Window,
        requested: Option<Size<Pixels>>,
        min_size: [f32; 2],
        cx: &App,
    ) -> Self {
        let rounding = if cfg!(target_os = "macos") {
            requested.map_or([0.; 2], |size| {
                round_trip(logical_size(window.viewport_size()), logical_size(size))
            })
        } else {
            [0.; 2]
        };
        let mut geometry = Self {
            outer: [0.; 4],
            display: None,
            inset: [0.; 2],
            display_state: DisplayState::Normal,
            rounding,
            min_size,
            has_normal: false,
        };
        geometry.refresh(window, cx);
        geometry
    }

    /// Seed normal bounds from a restored entry so a window that opens
    /// maximized/fullscreen retains its normal bounds underneath.
    pub(crate) fn seed(&mut self, entry: &WindowEntry) {
        if valid_window_bounds(entry.bounds, self.min_size) {
            self.outer = entry.bounds;
            self.inset = entry.inset;
            self.display = entry.display.clone();
            self.display_state = entry.display_state;
            self.has_normal = true;
        }
    }

    /// Refresh from live window state. Ignores degenerate/minimized bounds
    /// and preserves normal bounds beneath maximized or fullscreen states.
    pub(crate) fn refresh(&mut self, window: &Window, cx: &App) -> bool {
        #[cfg(target_os = "windows")]
        {
            // rcNormalPosition remains valid even while the live window is minimized.
            let origin = window.bounds().origin;
            let scale = window.scale_factor();
            if f32::from(origin.x) * scale <= -32000. && f32::from(origin.y) * scale <= -32000. {
                return false;
            }
        }
        let bounds = window.window_bounds();
        let display = window
            .display(cx)
            .or_else(|| cx.primary_display())
            .and_then(|display| display.uuid().ok())
            .map(|uuid| uuid.to_string());
        let viewport = logical_size(window.viewport_size());
        let (candidate_state, candidate_outer) = match bounds {
            WindowBounds::Fullscreen(rect) => (DisplayState::Fullscreen, logical(rect)),
            WindowBounds::Maximized(rect) => (DisplayState::Maximized, logical(rect)),
            // AppKit reports a windowed rectangle while the zoom button is active.
            WindowBounds::Windowed(rect) if window.is_maximized() => {
                (DisplayState::Maximized, logical(rect))
            }
            WindowBounds::Windowed(rect) => (DisplayState::Normal, logical(rect)),
        };
        // X11 can still report Windowed or Maximized in fullscreen.
        let state = if window.is_fullscreen() {
            DisplayState::Fullscreen
        } else {
            candidate_state
        };
        self.apply_snapshot(candidate_outer, display, viewport, state)
    }

    pub(crate) fn apply_snapshot(
        &mut self,
        candidate_outer: [f32; 4],
        display: Option<String>,
        viewport: [f32; 2],
        candidate_state: DisplayState,
    ) -> bool {
        // Ignore degenerate or OS minimized sentinel rects (such as Windows'
        // (-32000, -32000) minimize position or collapsed sizes).
        if is_minimized_or_degenerate(candidate_outer, self.min_size) {
            return false;
        }

        let (outer, inset, has_normal) = match candidate_state {
            DisplayState::Normal => {
                // AppKit reports the outer frame but accepts a content size.
                // Some frames also gain one point at creation. Keep that
                // conversion stable across reopening and later resizes.
                let mut inset = self.inset;
                if cfg!(target_os = "macos") {
                    let candidate = size_inset(
                        [candidate_outer[2], candidate_outer[3]],
                        viewport,
                        self.rounding,
                    );
                    if candidate
                        .into_iter()
                        .all(|delta| (-1. ..=256.).contains(&delta))
                    {
                        inset = candidate;
                    }
                }
                (candidate_outer, inset, true)
            }
            DisplayState::Maximized | DisplayState::Fullscreen => {
                if self.has_normal {
                    (self.outer, self.inset, true)
                } else {
                    (candidate_outer, self.inset, true)
                }
            }
        };

        let changed = (self.outer, &self.display, self.inset, self.display_state)
            != (outer, &display, inset, candidate_state);
        self.outer = outer;
        self.display = display;
        self.inset = inset;
        self.display_state = candidate_state;
        self.has_normal = has_normal;
        changed
    }

    pub(crate) fn has_valid_normal(&self) -> bool {
        self.has_normal && valid(self.outer)
    }
}

pub(crate) fn is_minimized_or_degenerate(rect: [f32; 4], min_size: [f32; 2]) -> bool {
    !rect.iter().all(|n| n.is_finite())
        || rect[2] < min_size[0]
        || rect[3] < min_size[1]
        || rect[2] <= 0.
        || rect[3] <= 0.
        || rect[0] <= -16_000.
        || rect[1] <= -16_000.
}

pub(crate) fn logical_size(size: Size<Pixels>) -> [f32; 2] {
    [size.width.into(), size.height.into()]
}

fn round_trip(actual: [f32; 2], requested: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| {
        let delta = actual[i] - requested[i];
        if delta.abs() <= 1. { delta } else { 0. }
    })
}

fn size_inset(outer: [f32; 2], client: [f32; 2], rounding: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| outer[i] - client[i] + rounding[i])
}

pub(crate) fn logical(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    ]
}

pub(crate) fn valid(rect: [f32; 4]) -> bool {
    rect.iter().all(|n| n.is_finite()) && rect[2] > 0. && rect[3] > 0.
}

pub(crate) fn valid_window_bounds(rect: [f32; 4], min_size: [f32; 2]) -> bool {
    rect.iter().all(|n| n.is_finite()) && rect[2] >= min_size[0] && rect[3] >= min_size[1]
}

pub(crate) fn restore(
    rect: [f32; 4],
    saved_display: Option<&str>,
    inset: [f32; 2],
    cx: &App,
) -> (Bounds<Pixels>, Option<DisplayId>) {
    restore_with(
        rect,
        saved_display,
        inset,
        DEFAULT_FRAME_SIZE,
        MIN_FRAME_SIZE,
        cx,
    )
}

pub(crate) fn restore_with(
    rect: [f32; 4],
    saved_display: Option<&str>,
    inset: [f32; 2],
    default_size: [f32; 2],
    min_size: [f32; 2],
    cx: &App,
) -> (Bounds<Pixels>, Option<DisplayId>) {
    let mut displays = cx.displays();
    let primary = cx.primary_display();
    let primary_id = primary.as_ref().map(|display| display.id());
    if let Some(primary) = primary
        && !displays.iter().any(|display| display.id() == primary.id())
    {
        displays.push(primary);
    }
    let areas: Vec<_> = displays
        .iter()
        .map(|display| logical(display.visible_bounds()))
        .collect();
    let known = saved_display.and_then(|uuid| {
        displays.iter().position(|display| {
            display
                .uuid()
                .ok()
                .is_some_and(|candidate| candidate.to_string() == uuid)
        })
    });
    let primary = displays
        .iter()
        .position(|display| Some(display.id()) == primary_id);
    let target = valid_window_bounds(rect, min_size)
        .then(|| choose_area(rect, &areas, known, primary))
        .flatten();
    if let Some(index) = target {
        return (
            client_bounds(rect, inset, areas[index], min_size),
            Some(displays[index].id()),
        );
    }
    let dimensions = if valid_window_bounds(rect, min_size) {
        client_size([rect[2], rect[3]], inset, min_size)
    } else {
        size(px(default_size[0]), px(default_size[1]))
    };
    (Bounds::centered(primary_id, dimensions, cx), primary_id)
}

pub(crate) fn restore_window_bounds(
    saved: Option<&WindowEntry>,
    default_size: [f32; 2],
    min_size: [f32; 2],
    fallback_display: Option<DisplayId>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let Some(entry) = saved else {
        return (
            WindowBounds::Windowed(Bounds::centered(
                fallback_display,
                size(px(default_size[0]), px(default_size[1])),
                cx,
            )),
            fallback_display,
        );
    };
    if !valid_window_bounds(entry.bounds, min_size) {
        return (
            WindowBounds::Windowed(Bounds::centered(
                fallback_display,
                size(px(default_size[0]), px(default_size[1])),
                cx,
            )),
            fallback_display,
        );
    }
    let (bounds, display_id) = restore_with(
        entry.bounds,
        entry.display.as_deref(),
        entry.inset,
        default_size,
        min_size,
        cx,
    );
    let window_bounds = match entry.display_state {
        DisplayState::Normal => WindowBounds::Windowed(bounds),
        DisplayState::Maximized => WindowBounds::Maximized(bounds),
        DisplayState::Fullscreen => WindowBounds::Fullscreen(bounds),
    };
    (window_bounds, display_id)
}

fn choose_area(
    rect: [f32; 4],
    areas: &[[f32; 4]],
    known: Option<usize>,
    primary: Option<usize>,
) -> Option<usize> {
    known.filter(|&index| valid(areas[index])).or_else(|| {
        (0..areas.len())
            .filter(|&index| valid(areas[index]))
            .max_by(|&a, &b| {
                let (area_a, distance_a) = overlap_and_distance(rect, areas[a]);
                let (area_b, distance_b) = overlap_and_distance(rect, areas[b]);
                area_a
                    .total_cmp(&area_b)
                    .then_with(|| distance_b.total_cmp(&distance_a))
                    .then_with(|| (Some(a) == primary).cmp(&(Some(b) == primary)))
            })
    })
}

fn client_size(outer: [f32; 2], inset: [f32; 2], min_size: [f32; 2]) -> Size<Pixels> {
    size(
        px((outer[0] - inset[0]).max(min_size[0])),
        px((outer[1] - inset[1]).max(min_size[1])),
    )
}

fn client_bounds(
    rect: [f32; 4],
    inset: [f32; 2],
    area: [f32; 4],
    min_size: [f32; 2],
) -> Bounds<Pixels> {
    // The minimum applies to the usable client. A bad saved decoration must
    // not consume the whole frame. Fit the enlarged frame before positioning.
    let [x, y, w, h] = rect;
    let outer = [
        x,
        y,
        w.max(min_size[0] + inset[0]),
        h.max(min_size[1] + inset[1]),
    ];
    let [x, y, w, h] = fit(outer, area, min_size);
    let client = client_size([w, h], inset, min_size);
    Bounds::new(
        point(px(x), px(y)),
        size(
            client.width.min(px(area[2])),
            client.height.min(px(area[3])),
        ),
    )
}

fn overlap_and_distance(rect: [f32; 4], area: [f32; 4]) -> (f64, f64) {
    let [x, y, w, h] = rect.map(f64::from);
    let [left, top, width, height] = area.map(f64::from);
    let overlap_width = ((x + w).min(left + width) - x.max(left)).max(0.);
    let overlap_height = ((y + h).min(top + height) - y.max(top)).max(0.);
    let center_x = x + w / 2.;
    let center_y = y + h / 2.;
    let dx = center_x - center_x.clamp(left, left + width);
    let dy = center_y - center_y.clamp(top, top + height);
    (overlap_width * overlap_height, dx * dx + dy * dy)
}

fn fit(rect: [f32; 4], area: [f32; 4], min_size: [f32; 2]) -> [f32; 4] {
    let [x, y, width, height] = rect;
    let [left, top, available_width, available_height] = area;
    let width = width.max(min_size[0]).min(available_width);
    let height = height.max(min_size[1]).min(available_height);
    [
        x.clamp(left, left + (available_width - width)),
        y.clamp(top, top + (available_height - height)),
        width,
        height,
    ]
}

#[cfg(test)]
mod tests {
    use super::{
        DisplayState, Geometry, MIN_FRAME_SIZE, MIN_MAIN_SIZE, choose_area, client_bounds, fit,
        is_minimized_or_degenerate, logical, overlap_and_distance, round_trip, size_inset, valid,
    };

    #[test]
    fn display_recovery_keeps_visible_bounds_in_logical_coordinates() {
        let main = [0., 24., 1200., 752.];
        let left = [-900., 24., 900., 650.];
        let on_left = [-800., 120., 540., 320.];
        assert!(overlap_and_distance(on_left, left).0 > overlap_and_distance(on_left, main).0);
        assert_eq!(fit(on_left, left, MIN_FRAME_SIZE), on_left);
        assert_eq!(fit(on_left, main, MIN_FRAME_SIZE), [0., 120., 540., 320.]);
        assert_eq!(fit([1500., -80., 2000., 3000.], main, MIN_FRAME_SIZE), main);
        let offscreen = [-1800., 150., 500., 300.];
        assert!(overlap_and_distance(offscreen, left).1 < overlap_and_distance(offscreen, main).1);
        assert_eq!(
            fit(offscreen, left, MIN_FRAME_SIZE),
            [-900., 150., 500., 300.]
        );
        assert_eq!(
            choose_area(on_left, &[main, left], Some(0), Some(0)),
            Some(0)
        );
        assert_eq!(choose_area(on_left, &[main], None, Some(0)), Some(0));
        assert_eq!(
            fit([2., 30., 40., 60.], main, MIN_FRAME_SIZE),
            [2., 30., 160., 160.]
        );
        assert_eq!(
            fit([2., 30., 40., 60.], [0., 0., 120., 80.], MIN_FRAME_SIZE),
            [0., 0., 120., 80.]
        );
        assert!(!valid([0., f32::INFINITY, 500., 300.]));
        assert!(!valid([0., 0., -500., 300.]));
    }

    #[test]
    fn damaged_insets_cannot_collapse_the_restored_client() {
        let rect = [20., 30., 200., 200.];
        let inset = [200., 200.];
        assert_eq!(
            logical(client_bounds(
                rect,
                inset,
                [0., 0., 900., 650.],
                MIN_FRAME_SIZE
            )),
            [20., 30., 160., 160.]
        );
        assert_eq!(
            logical(client_bounds(
                rect,
                inset,
                [0., 0., 120., 80.],
                MIN_FRAME_SIZE
            )),
            [0., 0., 120., 80.]
        );
        assert_eq!(
            logical(client_bounds(
                [0., 700., 480., 160.],
                [0., 32.],
                [0., 0., 900., 800.],
                MIN_FRAME_SIZE
            )),
            [0., 608., 480., 160.]
        );
    }

    #[test]
    fn measured_client_rounding_is_inverted_before_appkit_reopens() {
        let area = [0., 0., 1200., 768.];
        let requested = [800., 540.];
        let client = [800., 541.];
        let outer = [40., 72., 800., 573.];
        let rounding = round_trip(client, requested);
        let inset = size_inset([outer[2], outer[3]], client, rounding);
        assert_eq!(inset, [0., 33.]);
        assert_eq!(
            logical(client_bounds(outer, inset, area, MIN_FRAME_SIZE)),
            [40., 72., 800., 540.]
        );
        let resized = [40., 72., 600., 479.];
        let resized_inset = size_inset([resized[2], resized[3]], [600., 447.], rounding);
        assert_eq!(resized_inset, inset);
        assert_eq!(
            logical(client_bounds(resized, resized_inset, area, MIN_FRAME_SIZE)),
            [40., 72., 600., 446.]
        );
    }

    #[test]
    fn minimized_and_maximized_preserve_normal_bounds() {
        let mut geom = Geometry {
            outer: [0.; 4],
            display: None,
            inset: [0.; 2],
            display_state: DisplayState::Normal,
            rounding: [0.; 2],
            min_size: MIN_MAIN_SIZE,
            has_normal: false,
        };
        assert!(geom.apply_snapshot(
            [100., 80., 1100., 720.],
            Some("disp-1".into()),
            [1100., 692.],
            DisplayState::Normal,
        ));
        let normal = geom.outer;
        let inset = geom.inset;
        assert!(geom.apply_snapshot(
            [0., 0., 1920., 1080.],
            Some("disp-1".into()),
            [1920., 1080.],
            DisplayState::Maximized,
        ));
        assert_eq!(geom.display_state, DisplayState::Maximized);
        assert_eq!(geom.outer, normal);
        assert_eq!(geom.inset, inset);

        // Windows-style minimized sentinel must be ignored completely.
        assert!(!geom.apply_snapshot(
            [-32000., -32000., 160., 28.],
            Some("disp-1".into()),
            [160., 28.],
            DisplayState::Normal,
        ));
        assert_eq!(geom.display_state, DisplayState::Maximized);
        assert_eq!(geom.outer, normal);
        assert!(is_minimized_or_degenerate(
            [-32000., -32000., 1200., 800.],
            MIN_MAIN_SIZE
        ));
        assert!(is_minimized_or_degenerate(
            [0., 0., 240., 180.],
            MIN_MAIN_SIZE
        ));
        assert!(is_minimized_or_degenerate(
            [0., 0., 0., 800.],
            MIN_MAIN_SIZE
        ));
        assert!(is_minimized_or_degenerate(
            [f32::NAN, 0., 1200., 800.],
            MIN_MAIN_SIZE
        ));
    }
}
