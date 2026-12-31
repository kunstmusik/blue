//! Keep the clock outside the cached Score. The two marks use the same frame's
//! measured scroll viewports, including any follow or layout clamp in prepaint.
use super::*;
use crate::workbench::{PanelKey, Workbench, score_panel::visible_tab};
use gpui_kit::component::dock::{DockArea, PanelId};

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub(super) axis: Axis,
    pub(super) ruler_top: f32,
    pub(super) rem: Pixels,
    pub(super) stationary: bool,
}

impl Timeline {
    pub(super) fn stationary_progress(&self, cx: &App) -> bool {
        // Nested PolyObjects have their own axis and no project clock.
        // Navigation back to the root redraws with the latest position.
        if !self.path.is_empty() {
            return true;
        }
        let Some(layout) = self.playhead else {
            return false;
        };
        let offset = self.synced_scroll.get();
        layout.stationary
            && self.scroll.offset() == offset
            && self.header_scroll.offset().x == offset.x
            && self.left_scroll.offset().y == offset.y
            && self.clock_beat(cx).is_none_or(|beat| {
                beat < layout.axis.ruler_horizon
                    && layout.axis.x(beat) < MAX_CUE_X
                    && (!self.follow_playhead || !self.outside_view(layout.axis, beat, layout.rem))
            })
    }

    fn clock_beat(&self, cx: &App) -> Option<f64> {
        let transport = self
            .project
            .read(cx)
            .transport()
            .filter(|_| self.path.is_empty())?;
        self.player
            .read(cx)
            .score_beat(transport)
            .filter(|b| b.is_finite() && *b >= 0.)
    }
}

impl Workbench {
    // GPUI Kit caches each dock panel. A notification anywhere inside it
    // rebuilds the entire panel, so the clock belongs beside the dock.
    pub(in crate::workbench) fn dock_playhead(
        &self,
        area: &DockArea,
        cx: &App,
    ) -> Option<AnyElement> {
        let id = self.pane_for(PanelKey::Score, cx)?.entity_id().into();
        visible_tab(area, id)?;
        self.panel_playhead(id, cx)
    }

    pub(in crate::workbench) fn panel_playhead(&self, id: PanelId, cx: &App) -> Option<AnyElement> {
        let view = self.timeline.clone()?;
        let beat = view.read(cx).clock_beat(cx)?;
        let score: PanelId = self.pane_for(PanelKey::Score, cx)?.entity_id().into();
        if score != id {
            return None;
        }
        Some(
            canvas(
                move |_, window, cx| {
                    let timeline = view.read(cx);
                    let layout = timeline.playhead?;
                    let header = timeline.header_scroll.bounds();
                    let body = timeline.scroll.bounds();
                    let header_x = timeline.header_scroll.offset().x;
                    let body_x = timeline.scroll.offset().x;
                    let clip = timeline.playhead_clip.get();
                    let left = layout.rem * layout.axis.x(beat);
                    // The dock overlay does not inherit the Score pane's mask.
                    // Locate each mark in its original scroll space before clipping.
                    let mut mark = |viewport: Bounds<Pixels>,
                                    x: Pixels,
                                    top: Pixels,
                                    height: Pixels,
                                    line: Div| {
                        let bounds = Bounds::new(
                            viewport.origin + point(left + x, top),
                            size(layout.rem * 0.125, height),
                        )
                        .intersect(&viewport)
                        .intersect(&clip);
                        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                            return None;
                        }
                        let mut line = line
                            .size_full()
                            .bg(rgb(palette::PLAYHEAD))
                            .into_any_element();
                        line.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                        Some(line)
                    };
                    let ruler = mark(
                        header,
                        header_x,
                        layout.rem * layout.ruler_top,
                        layout.rem * RULER_HEIGHT,
                        div().debug_selector(|| "timeline-primary-playhead".into()),
                    );
                    let score = mark(
                        body,
                        body_x,
                        px(0.),
                        body.size.height,
                        div().debug_selector(|| "timeline-playhead".into()).child(
                            div()
                                .size_full()
                                .debug_selector(|| "timeline-score-playhead".into()),
                        ),
                    );
                    Some([ruler, score])
                },
                |_, marks, window, cx| {
                    for mut line in marks.into_iter().flatten().flatten() {
                        line.paint(window, cx);
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }
}
