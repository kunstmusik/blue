//! Sizes are logical units. A pointer drag lives only as long as its preview's
//! focus scope. Kit's dock extents and drag machinery never see this gesture.
use crate::{
    style::{palette, scale, unit},
    workbench::{
        PanelKey, Workbench,
        geometry::splitter::{Editor, Resize},
    },
};
use gpui_kit::{
    component::{ActiveTheme, dock::DockPlacement},
    prelude::FluentBuilder,
    *,
};

type Target = (PanelKey, DockPlacement);
pub(in crate::workbench) type PreviewResize = Resize<Frame, Target>;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::workbench) struct Frame {
    owner: Option<EntityId>,
    area: Bounds<Pixels>,
    viewport: Size<Pixels>,
    rem: Pixels,
    active: bool,
}

fn minimum(edge: DockPlacement) -> f32 {
    if edge == DockPlacement::Bottom {
        180.
    } else {
        240.
    }
}

pub(super) fn visible_extent(
    edge: DockPlacement,
    area: Size<Pixels>,
    rem: Pixels,
    extent: f32,
) -> f32 {
    let available = if edge == DockPlacement::Bottom {
        area.height
    } else {
        area.width
    };
    // Match the overlay's relative(0.8) cap, including when the entire
    // visible preview is smaller than its normal minimum.
    let max = (f32::from(available) * 0.8 / scale(rem)).clamp(0., 65536.);
    extent.clamp(minimum(edge).min(max), max)
}

impl Workbench {
    fn desired_preview(&self, (panel, edge): Target) -> f32 {
        self.preview_size(panel, edge)
            .unwrap_or(match edge {
                DockPlacement::Left => 240.,
                DockPlacement::Right => 310.,
                // Room for the header, toolbar, channel strips, pan and meters.
                DockPlacement::Bottom if panel == PanelKey::Mixer => 480.,
                _ => 245.,
            })
            .max(minimum(edge))
    }

    pub(in crate::workbench) fn preview_pixels(
        &self,
        panel: PanelKey,
        edge: DockPlacement,
        cx: &App,
    ) -> Pixels {
        let target = (panel, edge);
        let logical = self
            .preview_focus
            .resize
            .as_ref()
            .filter(|drag| drag.key == target)
            .map_or_else(|| self.desired_preview(target), |drag| drag.preview);
        px(logical * scale(cx.theme().font_size))
    }

    pub(super) fn preview_splitter(
        &self,
        panel: PanelKey,
        edge: DockPlacement,
        extent: Pixels,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let key = (panel, edge);
        let focus = &self.preview_focus.splitter;
        let stacked = edge == DockPlacement::Bottom;
        let grip = div()
            .id("blue-slideout-resize")
            .debug_selector(|| "blue-slideout-resize".into())
            .role(Role::Splitter)
            .aria_label("Resize panel preview")
            .aria_value(format!(
                "{:.0} pixels",
                f32::from(extent) / scale(cx.theme().font_size)
            ))
            .track_focus(focus)
            .tab_index(0)
            .absolute()
            .occlude()
            .top_0()
            .map(|grip| match edge {
                DockPlacement::Left => grip
                    .right_0()
                    .bottom_0()
                    .w(unit(6.))
                    .border_r_1()
                    .cursor_ew_resize(),
                DockPlacement::Right => grip
                    .left_0()
                    .bottom_0()
                    .w(unit(6.))
                    .border_l_1()
                    .cursor_ew_resize(),
                _ => grip
                    .left_0()
                    .right_0()
                    .h(unit(6.))
                    .border_t_1()
                    .cursor_row_resize(),
            })
            .border_color(rgb(if self.resizing() {
                palette::PRIMARY
            } else {
                palette::BORDER
            }))
            .hover(|s| s.border_color(rgb(palette::PRIMARY)))
            .focus_visible(|s| s.border(unit(2.)).border_color(rgb(palette::FOCUS)));
        Self::bind_handle(grip, key, focus, stacked, cx)
    }
}

impl Editor<Frame, Target> for Workbench {
    fn resizing(&self) -> bool {
        self.preview_focus.resize.is_some()
    }

    fn resize(&mut self) -> &mut Option<PreviewResize> {
        &mut self.preview_focus.resize
    }

    fn current_handle(
        &self,
        key: Target,
        focus: &FocusHandle,
        window: &Window,
        cx: &Context<Self>,
    ) -> bool {
        Self::owns_window(window, cx)
            && self.preview_focus.splitter == *focus
            && self.split_frame(key, window, cx).active
    }

    fn split_frame(&self, (panel, edge): Target, window: &Window, cx: &App) -> Frame {
        Frame {
            owner: crate::window_content_id(window, cx),
            area: self.area.read(cx).bounds(),
            viewport: crate::window_frame::content_size(window),
            rem: window.rem_size(),
            active: self
                .slideout(cx)
                .is_some_and(|(_, at, _, pane)| at == edge && pane.read(cx).key == panel)
                && !self.area.read(cx).is_zoomed()
                && !self.frames.pending(),
        }
    }

    fn extent_delta((_, edge): Target, delta: f32) -> f32 {
        if edge == DockPlacement::Left {
            delta
        } else {
            -delta
        }
    }

    fn extent(&self, key: Target, frame: Frame) -> f32 {
        Self::limit(key, frame, self.desired_preview(key))
    }

    fn limit((_, edge): Target, frame: Frame, extent: f32) -> f32 {
        visible_extent(edge, frame.area.size, frame.rem, extent)
    }

    fn commit(&mut self, (panel, edge): Target, frame: Frame, extent: f32, cx: &mut Context<Self>) {
        if frame.active && frame.owner == Some(cx.entity_id()) && extent >= 1. {
            self.save_preview_size(panel, edge, extent, cx);
        }
    }
}
