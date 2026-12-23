//! A fitted, non-modal GPUI window. Forward project actions through the
//! workbench root after the callback releases this frame.
use super::{BsbSurface, Workbench};
use crate::{
    project::ProjectEditor,
    workbench::frame_actions::{FrameRoute, project_actions},
};
use gpui_kit::*;

pub(super) fn fit(content: Size<Pixels>, window: &Window, cx: &App) -> Size<Pixels> {
    let scale = f32::from(window.rem_size()) / 16.;
    let available = window
        .display(cx)
        .map(|d| d.bounds().size)
        .unwrap_or_else(|| window.viewport_size());
    size(
        (content.width * scale)
            .ceil()
            .min(available.width - px(32.))
            .max(px(32.)),
        (content.height * scale)
            .ceil()
            .min(available.height - px(80.))
            .max(px(32.)),
    )
}

pub(in crate::workbench) struct EffectFrame {
    owner: WeakEntity<Workbench>,
    pub(super) surface: Entity<BsbSurface>,
    focus: FocusHandle,
    requested: Size<Pixels>,
    /// Whether the last request made room for Blue's own frame.
    framed: bool,
}

impl EffectFrame {
    fn refresh_commands(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if let Some(owner) = self.owner.upgrade()
            && crate::window_content_id(win, cx) == Some(cx.entity_id())
            && owner
                .read(cx)
                .effects
                .contains(win.window_handle(), cx.entity_id())
        {
            if win.is_window_active() && cfg!(any(test, target_os = "macos")) {
                crate::menus::sync_native(owner.read(cx).playback_checks(cx), cx);
            }
            cx.notify();
        }
    }

    pub(super) fn new(
        owner: WeakEntity<Workbench>,
        project: Entity<ProjectEditor>,
        target: String,
        requested: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = window.window_handle();
        let route = FrameRoute {
            owner: owner.clone(),
            frame: handle,
            root: cx.entity_id(),
        };
        window.on_window_should_close(cx, move |win, cx| {
            if crate::window_content_id(win, cx) != Some(route.root)
                || route.owner.upgrade().is_none()
            {
                return true;
            }
            // Native close handlers hold the window until they return.
            // GPUI must be able to restore its handler before the frame dies.
            let route = route.clone();
            cx.spawn(async move |cx| {
                cx.update(move |cx| route.defer(Box::new(crate::CloseWindow), cx));
            })
            .detach();
            false
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let surface = cx.new(|cx| BsbSurface::effect(project, owner.clone(), target, handle, cx));
        cx.observe(&surface, |_, _, cx| cx.notify()).detach();
        if let Some(wb) = owner.upgrade() {
            cx.observe_in(&wb, window, |this, _, window, cx| {
                this.refresh_commands(window, cx)
            })
            .detach();
        }
        cx.on_focus_lost(window, |this, win, cx| {
            if crate::window_content_id(win, cx) == Some(cx.entity_id()) {
                this.focus.focus(win, cx);
            }
        })
        .detach();
        let activate = |this: &mut Self, win: &mut Window, cx: &mut Context<Self>| {
            this.refresh_commands(win, cx);
            if win.is_window_active()
                && crate::window_content_id(win, cx) == Some(cx.entity_id())
                && let Some(owner) = this.owner.upgrade()
                && owner
                    .read(cx)
                    .effects
                    .contains(win.window_handle(), cx.entity_id())
            {
                owner.update(cx, |wb, cx| wb.select_for_control(win.window_handle(), cx));
            }
        };
        cx.observe_window_activation(window, activate).detach();
        cx.defer_in(window, activate);
        Self {
            owner,
            surface,
            focus,
            requested,
            framed: false,
        }
    }
}

impl Render for EffectFrame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .debug_selector(|| "effect-interface".into());
        let wanted = fit(self.surface.read(cx).effect_size(), window, cx);
        let decorations = window.window_decorations();
        let framed = matches!(decorations, Decorations::Client { .. });
        // The window manager owns the size of a maximized or tiled window. A
        // changed effect takes its size once the window is restored.
        let held = window.is_maximized()
            || window.is_fullscreen()
            || matches!(decorations, Decorations::Client { tiling } if tiling.is_tiled());
        if !held && (self.requested, self.framed) != (wanted, framed) {
            (self.requested, self.framed) = (wanted, framed);
            cx.defer_in(window, move |this, win, cx| {
                if (this.requested, this.framed) == (wanted, framed)
                    && crate::window_content_id(win, cx) == Some(cx.entity_id())
                {
                    win.resize(wanted + crate::window_frame::overhead(win));
                }
            });
        }
        if let Some(owner) = self.owner.upgrade() {
            let wb = owner.read(cx);
            for action in project_actions(wb, cx) {
                let route = FrameRoute {
                    owner: self.owner.clone(),
                    frame: window.window_handle(),
                    root: cx.entity_id(),
                };
                body = body.on_boxed_action(&*action, move |action, win, cx| {
                    if win.window_handle() == route.frame {
                        route.defer(action.boxed_clone(), cx);
                    }
                });
            }
        }
        let route = FrameRoute {
            owner: self.owner.clone(),
            frame: window.window_handle(),
            root: cx.entity_id(),
        };
        crate::window_frame::frame(
            body.child(self.surface.clone()),
            move |window, cx| route.close(window, cx),
            window,
            cx,
        )
    }
}
