//! A fitted, non-modal GPUI window. Forward project actions through the
//! workbench root after the callback releases this frame.
use super::{BsbSurface, Workbench};
use crate::{
    project::ProjectEditor,
    workbench::frame_actions::{FrameRoute, project_actions},
};
use gpui_kit::*;

pub(super) const MIN_EFFECT_SIZE: [f32; 2] = [32., 32.];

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
    session_id: u64,
    target: String,
    requested: Size<Pixels>,
    /// Whether the last request made room for Blue's own frame.
    framed: bool,
    geometry: crate::window_layout::bounds::Geometry,
    reset_rev: u64,
    reset_resize: crate::window_layout::ResetResize,
    _bounds_subs: Vec<Subscription>,
}

impl EffectFrame {
    fn save_bounds(&mut self, window: &mut Window, cx: &mut App) {
        if self.session_id == 0 || crate::window_layout::reset_revision(cx) != self.reset_rev {
            return;
        }
        if self.reset_resize.observing(window) {
            self.geometry.refresh(window, cx);
            return;
        }
        if self.geometry.refresh(window, cx)
            && self.geometry.has_valid_normal()
            && self.geometry.display_state == crate::window_layout::bounds::DisplayState::Normal
        {
            crate::window_layout::set_session_editor_bounds(
                self.session_id,
                crate::window_layout::SessionEditorKind::EffectInterface,
                self.target.clone(),
                crate::window_layout::SessionEditorBounds {
                    outer: self.geometry.outer,
                    inset: self.geometry.inset,
                    display: self.geometry.display.clone(),
                },
                cx,
            );
        }
    }

    fn reset_bounds(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = crate::window_layout::reset_revision(cx);
        if current == self.reset_rev {
            return;
        }
        self.reset_rev = current;
        let wanted = fit(self.surface.read(cx).effect_size(), window, cx);
        self.requested = wanted;
        self.framed = matches!(window.window_decorations(), Decorations::Client { .. });
        self.reset_resize
            .start(wanted + crate::window_frame::overhead(window), window, cx);
        self.geometry.refresh(window, cx);
    }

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
        session_id: u64,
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
        let surface =
            cx.new(|cx| BsbSurface::effect(project, owner.clone(), target.clone(), handle, cx));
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
        let restored = crate::window_layout::session_editor_bounds(
            session_id,
            crate::window_layout::SessionEditorKind::EffectInterface,
            &target,
            cx,
        );
        let geometry = crate::window_layout::bounds::Geometry::with_min(
            window,
            restored
                .as_ref()
                .map(|_| window.viewport_size())
                .or(Some(requested)),
            MIN_EFFECT_SIZE,
            cx,
        );
        let reset_rev = crate::window_layout::reset_revision(cx);
        let bounds_subs = vec![
            cx.observe_window_bounds(window, |this, window, cx| {
                this.save_bounds(window, cx);
            }),
            cx.observe_window_display(window, |this, window, cx| {
                this.save_bounds(window, cx);
            }),
            cx.observe_global_in::<crate::window_layout::ResetRevision>(
                window,
                |this, window, cx| {
                    this.reset_bounds(window, cx);
                },
            ),
        ];
        Self {
            owner,
            surface,
            focus,
            session_id,
            target,
            requested,
            framed: restored.is_some()
                && matches!(window.window_decorations(), Decorations::Client { .. }),
            geometry,
            reset_rev,
            reset_resize: Default::default(),
            _bounds_subs: bounds_subs,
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
