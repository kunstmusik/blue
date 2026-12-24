//! Local input stays in the floating window. Project commands use its owner.
use super::{Playback, ProjectEditor, Workbench, frames::Frame};
use crate::{menus, window_content_id};
use gpui_kit::{
    component::{
        ActiveTheme,
        dock::{DockPlacement, NodeId, PaneRef},
    },
    *,
};

impl Frame {
    pub(super) fn install_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let host = window.window_handle();
        self.action_subscriptions.extend([
            cx.observe(&self.area, move |this, _, cx| {
                if let Some(owner) = this.owner.upgrade() {
                    owner.update(cx, |workbench, cx| {
                        if workbench.frames.contains_window(host) {
                            workbench.score_panel_layout_changed(cx);
                        }
                    });
                }
            }),
            cx.observe_in(&owner, window, |this, _, window, cx| {
                this.refresh_commands(window, cx);
            }),
            cx.observe_window_activation(window, move |this, window, cx| {
                this.refresh_commands(window, cx);
                if window.is_window_active()
                    && window_content_id(window, cx) == Some(cx.entity_id())
                    && let Some(owner) = this.registered_owner(window, cx)
                {
                    owner.update(cx, |workbench, cx| {
                        workbench.select_for_control(host, cx);
                        workbench.refresh_media(cx);
                    });
                }
            }),
            cx.on_focus_lost(window, |this, window, cx| {
                if this.registered_owner(window, cx).is_some()
                    && window_content_id(window, cx) == Some(cx.entity_id())
                {
                    this.focus.focus(window, cx);
                    window.defer(cx, |window, _| window.refresh());
                }
            }),
        ]);
        cx.defer_in(window, Self::refresh_commands);
    }

    fn registered_owner(&self, window: &Window, cx: &App) -> Option<Entity<Workbench>> {
        self.owner.upgrade().filter(|owner| {
            owner
                .read(cx)
                .frames
                .contains_window(window.window_handle())
        })
    }

    fn refresh_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window_content_id(window, cx) != Some(cx.entity_id()) {
            return;
        }
        let Some(owner) = self.registered_owner(window, cx) else {
            return;
        };
        if cfg!(any(target_os = "macos", test)) && window.is_window_active() {
            menus::sync_native(owner.read(cx).playback_checks(cx), cx);
        }
        cx.notify();
    }

    fn toggle_local_zoom(&self, window: &mut Window, cx: &mut Context<Self>) {
        if window_content_id(window, cx) != Some(cx.entity_id()) {
            return;
        }
        let Some(owner) = self.registered_owner(window, cx) else {
            return;
        };
        let area = self.area.read(cx);
        if area.is_zoomed() {
            self.area
                .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        } else if let Some(node) = self.focused_group(owner.read(cx), window, cx) {
            self.area
                .update(cx, |area, cx| area.set_zoomed_in(node, window, cx));
        }
    }

    fn focused_group(&self, owner: &Workbench, window: &Window, cx: &App) -> Option<NodeId> {
        let tree = self.area.read(cx).layout(DockPlacement::Center)?;
        let mut first = None;
        let mut focused = None;
        tree.root().walk(&mut |node| {
            let PaneRef::Tabs { panels, active_ix } = node.kind() else {
                return;
            };
            let Some(&selected) = panels.get(active_ix) else {
                return;
            };
            first.get_or_insert(node.id());
            if owner
                .pane_by_id(selected)
                .is_some_and(|pane| pane.focus_handle(cx).contains_focused(window, cx))
            {
                focused = Some(node.id());
            }
        });
        focused.or(first)
    }
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div()
            .track_focus(&self.focus)
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .debug_selector(|| "blue-floating-frame".into());
        if let Some(owner) = self.registered_owner(window, cx) {
            let workbench = owner.read(cx);
            let route = FrameRoute {
                owner: self.owner.clone(),
                frame: window.window_handle(),
                root: cx.entity_id(),
            };
            for action in project_actions(workbench, cx) {
                let route = route.clone();
                body = body.on_boxed_action(&*action, move |action, window, cx| {
                    if window.window_handle() == route.frame {
                        route.defer(action.boxed_clone(), cx);
                    }
                });
            }
            body = body.on_action(cx.listener(|this, _: &crate::ToggleGroupZoom, window, cx| {
                this.toggle_local_zoom(window, cx)
            }));
        }
        let body = super::file_drop::follow_external_drags(super::file_drop::on_files(
            body,
            cx,
            |_, _, _, _| {},
        ))
        .child(div().min_w_0().min_h_0().flex_1().child(self.area.clone()));
        let route = FrameRoute {
            owner: self.owner.clone(),
            frame: window.window_handle(),
            root: cx.entity_id(),
        };
        crate::window_frame::frame(body, move |window, cx| route.close(window, cx), window, cx)
    }
}

#[derive(Clone)]
pub(super) struct FrameRoute {
    pub(super) owner: WeakEntity<Workbench>,
    pub(super) frame: AnyWindowHandle,
    pub(super) root: EntityId,
}

impl FrameRoute {
    /// The close button of this window's title bar.
    pub(super) fn close(&self, window: &mut Window, cx: &mut App) {
        if self.owner.upgrade().is_none() {
            window.remove_window();
        } else {
            self.defer(Box::new(crate::CloseWindow), cx);
        }
    }

    pub(super) fn defer(&self, action: Box<dyn Action>, cx: &mut App) {
        let render_stop = if action.as_any().is::<crate::RenderStopProject>() {
            let Some(request) = self
                .owner
                .upgrade()
                .and_then(|owner| owner.read(cx).render_stop_request(cx))
            else {
                return;
            };
            Some(request)
        } else {
            None
        };
        let route = self.clone();
        // A reveal may target this same frame. Release its window before
        // dispatch so the destination is free to update and activate it.
        cx.defer(move |cx| route.dispatch(action.as_ref(), render_stop, cx));
    }

    fn dispatch(
        self,
        action: &dyn Action,
        render_stop: Option<super::transport::RenderStopRequest>,
        cx: &mut App,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let source_is_live = self
            .frame
            .read::<component::Root, _, _>(cx, |root, cx| {
                root.read(cx).view().entity_id() == self.root
            })
            .unwrap_or(false);
        let effect = owner.read(cx).effects.contains(self.frame, self.root);
        let track = owner.read(cx).track_editors.contains(self.frame, self.root);
        if !source_is_live
            || !(effect || track || owner.read(cx).frames.contains_window(self.frame))
        {
            return;
        }

        if track
            && action.as_any().is::<crate::CloseWindow>()
            && !self
                .frame
                .update(cx, |_, window, cx| {
                    owner.update(cx, |owner, cx| {
                        owner.settle_track_window(self.frame, window, cx)
                    })
                })
                .unwrap_or(false)
        {
            return;
        }
        let main = owner.read(cx).main_window;
        _ = main.update(cx, |_, window, cx| {
            if window_content_id(window, cx) != Some(owner.entity_id()) {
                return;
            }
            if let Some(request) = render_stop {
                owner.update(cx, |owner, cx| owner.render_stop(request, window, cx));
            } else if action.as_any().is::<crate::CloseWindow>() {
                owner.update(cx, |owner, cx| {
                    if effect {
                        owner.close_effect(self.frame, window, cx)
                    } else if track {
                        owner.close_track_window(self.frame, window, cx)
                    } else {
                        owner.close_frame(self.frame, window, cx)
                    }
                });
            } else {
                // Dispatch on the workbench's root path without moving either
                // window's focus through a different editor.
                let focus = owner.read(cx).focus.clone();
                focus.dispatch_action(action, window, cx);
            }
        });
    }
}

pub(super) fn project_actions(owner: &Workbench, cx: &App) -> Vec<Box<dyn Action>> {
    use crate::{
        ApplyProject, CloseWindow, DiscardProject, NextMarker, OpenProject, PreviousMarker,
        RedoProject, ResetLayout, Rewind, SaveAsProject, SaveProject, ToggleBottomDock, ToggleCsd,
        ToggleFollow, ToggleLeftDock, ToggleLoop, ToggleRightDock, UndoProject,
    };

    // Keep the frame's enabled commands aligned with the workbench. The
    // workbench still rechecks availability on dispatch.
    let project = match &owner.playback {
        Playback::Project(project) => Some(project.read(cx)),
        _ => None,
    };
    let history = project.and_then(ProjectEditor::history);
    let pending = project.is_some_and(|p| p.pending(cx))
        || owner.opcode_draft(cx)
        || owner.midi_dirty(cx)
        || owner.auxiliary_draft(cx);
    let (can_undo, can_redo) = owner.history_actions(project, cx);
    let can_cue = project.is_some_and(|p| p.transport().is_some() && p.can_set_range(cx));
    let area = owner.area.read(cx);
    let mut actions: Vec<Box<dyn Action>> = vec![
        Box::new(OpenProject),
        Box::new(crate::OpenExample),
        Box::new(crate::ImportCsd),
        Box::new(crate::ImportOrcSco),
        Box::new(CloseWindow),
        Box::new(ResetLayout),
        Box::new(crate::OpenCodeRepository),
        Box::new(crate::OpenCsoundOptions),
        Box::new(crate::OpenFTableConverter),
    ];
    for (available, action) in [
        (can_undo, Box::new(UndoProject) as Box<dyn Action>),
        (can_redo, Box::new(RedoProject)),
        (
            owner.share_source(cx).is_some(),
            Box::new(crate::OpenBlueShare),
        ),
        (
            project.is_some_and(|editor| Workbench::can_revert(editor, cx)),
            Box::new(crate::RevertProject),
        ),
        (project.is_some(), Box::new(crate::ImportMidiFile)),
        (project.is_some(), Box::new(crate::OpenMissingAudioAssets)),
        (
            owner.can_reset_console(super::PanelKey::JavaScriptConsole, cx),
            Box::new(crate::ReinitializeJavaScript),
        ),
        (
            owner.can_reset_console(super::PanelKey::PythonConsole, cx),
            Box::new(crate::ReinitializeJython),
        ),
        (owner.can_close_project(), Box::new(crate::CloseProject)),
        (history.is_some(), Box::new(SaveProject)),
        (history.is_some(), Box::new(SaveAsProject)),
        (owner.can_export_project(cx), Box::new(crate::RenderToDisk)),
        (
            owner.can_render_and_play(cx),
            Box::new(crate::RenderAndPlay),
        ),
        (owner.can_export_project(cx), Box::new(crate::RenderAndOpen)),
        (owner.can_export_project(cx), Box::new(crate::ShowDiskCsd)),
        (
            owner.can_export_project(cx),
            Box::new(crate::ShowRealtimeCsd),
        ),
        (
            owner.library_panels().is_some(),
            Box::new(crate::OpenEffectsLibrary),
        ),
        (
            owner.can_export_project(cx),
            Box::new(crate::ExportGeneratedCsd),
        ),
        (history.is_some(), Box::new(ToggleFollow)),
        (history.is_some(), Box::new(crate::ToggleFollowOnStart)),
        (history.is_some(), Box::new(crate::EditTempoMap)),
        (history.is_some(), Box::new(crate::EditMeterMap)),
        (pending, Box::new(ApplyProject)),
        (pending, Box::new(DiscardProject)),
        (owner.can_toggle_playback(cx), Box::new(ToggleCsd)),
        (
            owner.render_stop_request(cx).is_some(),
            Box::new(crate::RenderStopProject),
        ),
        (
            owner.can_audition(cx),
            Box::new(crate::AuditionScoreObjects),
        ),
        (can_cue, Box::new(PreviousMarker)),
        (can_cue, Box::new(NextMarker)),
        (can_cue, Box::new(crate::AddMarker)),
        (can_cue, Box::new(Rewind)),
        (can_cue, Box::new(ToggleLoop)),
        (area.has_dock(DockPlacement::Left), Box::new(ToggleLeftDock)),
        (
            area.has_dock(DockPlacement::Right),
            Box::new(ToggleRightDock),
        ),
        (
            area.has_dock(DockPlacement::Bottom),
            Box::new(ToggleBottomDock),
        ),
    ] {
        if available {
            actions.push(action);
        }
    }
    actions.extend(owner.panes().map(|pane| pane.read(cx).key.action()));
    actions
}
