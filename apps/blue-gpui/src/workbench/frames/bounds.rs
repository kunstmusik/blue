use gpui_kit::{App, Bounds, DisplayId, Pixels, Size, Window, WindowBounds, point, px, size};

const DEFAULT_SIZE: [f32; 2] = [760., 248.];
const MIN_SIZE: f32 = 160.;

pub(super) struct Geometry {
    pub(super) outer: [f32; 4],
    pub(super) display: Option<String>,
    pub(super) inset: [f32; 2],
    rounding: [f32; 2],
}

impl Geometry {
    pub(super) fn new(window: &Window, requested: Option<Size<Pixels>>, cx: &App) -> Self {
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
            rounding,
        };
        geometry.refresh(window, cx);
        geometry
    }

    pub(super) fn refresh(&mut self, window: &Window, cx: &App) -> bool {
        let bounds = window.window_bounds();
        let outer = logical(bounds.get_bounds());
        let display = window
            .display(cx)
            .or_else(|| cx.primary_display())
            .and_then(|display| display.uuid().ok())
            .map(|uuid| uuid.to_string());
        // AppKit reports the outer frame but accepts a content size. Some
        // frames also gain one point at creation. Keep that conversion stable
        // across reopening and later resizes. Other backends already report
        // dimensions in the units they accept when opening a window.
        let mut inset = self.inset;
        if cfg!(target_os = "macos") && matches!(bounds, WindowBounds::Windowed(_)) {
            let candidate = size_inset(
                [outer[2], outer[3]],
                logical_size(window.viewport_size()),
                self.rounding,
            );
            // A fullscreen transition can report a fullscreen viewport with
            // saved windowed bounds. Keep the last usable decoration there.
            if candidate
                .into_iter()
                .all(|delta| (-1. ..=256.).contains(&delta))
            {
                inset = candidate;
            }
        }
        let changed = (self.outer, &self.display, self.inset) != (outer, &display, inset);
        self.outer = outer;
        self.display = display;
        self.inset = inset;
        changed
    }
}

fn logical_size(size: Size<Pixels>) -> [f32; 2] {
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

fn logical(bounds: Bounds<Pixels>) -> [f32; 4] {
    [
        bounds.origin.x.into(),
        bounds.origin.y.into(),
        bounds.size.width.into(),
        bounds.size.height.into(),
    ]
}

pub(super) fn valid(rect: [f32; 4]) -> bool {
    rect.iter().all(|n| n.is_finite()) && rect[2] > 0. && rect[3] > 0.
}

pub(super) fn restore(
    rect: [f32; 4],
    saved_display: Option<&str>,
    inset: [f32; 2],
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
    let target = valid(rect)
        .then(|| choose_area(rect, &areas, known, primary))
        .flatten();
    if let Some(index) = target {
        return (
            client_bounds(rect, inset, areas[index]),
            Some(displays[index].id()),
        );
    }
    let dimensions = if valid(rect) {
        client_size([rect[2], rect[3]], inset)
    } else {
        size(px(DEFAULT_SIZE[0]), px(DEFAULT_SIZE[1]))
    };
    (Bounds::centered(primary_id, dimensions, cx), primary_id)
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

fn client_size(outer: [f32; 2], inset: [f32; 2]) -> Size<Pixels> {
    size(
        px((outer[0] - inset[0]).max(MIN_SIZE)),
        px((outer[1] - inset[1]).max(MIN_SIZE)),
    )
}

fn client_bounds(rect: [f32; 4], inset: [f32; 2], area: [f32; 4]) -> Bounds<Pixels> {
    // The minimum applies to the usable client. A bad saved decoration must
    // not consume the whole frame. Fit the enlarged frame before positioning.
    let [x, y, w, h] = rect;
    let outer = [x, y, w.max(MIN_SIZE + inset[0]), h.max(MIN_SIZE + inset[1])];
    let [x, y, w, h] = fit(outer, area);
    let client = client_size([w, h], inset);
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

fn fit(rect: [f32; 4], area: [f32; 4]) -> [f32; 4] {
    let [x, y, width, height] = rect;
    let [left, top, available_width, available_height] = area;
    let width = width.max(MIN_SIZE).min(available_width);
    let height = height.max(MIN_SIZE).min(available_height);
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
        choose_area, client_bounds, fit, logical, overlap_and_distance, round_trip, size_inset,
        valid,
    };

    #[test]
    fn display_recovery_keeps_visible_bounds_in_logical_coordinates() {
        let main = [0., 24., 1200., 752.];
        let left = [-900., 24., 900., 650.];
        let on_left = [-800., 120., 540., 320.];
        assert!(overlap_and_distance(on_left, left).0 > overlap_and_distance(on_left, main).0);
        assert_eq!(fit(on_left, left), on_left);
        assert_eq!(fit(on_left, main), [0., 120., 540., 320.]);
        assert_eq!(fit([1500., -80., 2000., 3000.], main), main);
        let offscreen = [-1800., 150., 500., 300.];
        assert!(overlap_and_distance(offscreen, left).1 < overlap_and_distance(offscreen, main).1);
        assert_eq!(fit(offscreen, left), [-900., 150., 500., 300.]);
        assert_eq!(
            choose_area(on_left, &[main, left], Some(0), Some(0)),
            Some(0)
        );
        assert_eq!(choose_area(on_left, &[main], None, Some(0)), Some(0));
        assert_eq!(fit([2., 30., 40., 60.], main), [2., 30., 160., 160.]);
        assert_eq!(
            fit([2., 30., 40., 60.], [0., 0., 120., 80.]),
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
            logical(client_bounds(rect, inset, [0., 0., 900., 650.])),
            [20., 30., 160., 160.]
        );
        assert_eq!(
            logical(client_bounds(rect, inset, [0., 0., 120., 80.])),
            [0., 0., 120., 80.]
        );
        assert_eq!(
            logical(client_bounds(
                [0., 700., 480., 160.],
                [0., 32.],
                [0., 0., 900., 800.]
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
            logical(client_bounds(outer, inset, area)),
            [40., 72., 800., 540.]
        );
        let resized = [40., 72., 600., 479.];
        let resized_inset = size_inset([resized[2], resized[3]], [600., 447.], rounding);
        assert_eq!(resized_inset, inset);
        assert_eq!(
            logical(client_bounds(resized, resized_inset, area)),
            [40., 72., 600., 446.]
        );
    }
}
