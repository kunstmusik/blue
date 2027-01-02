//! Local input stays in the floating window. Project commands use its owner.
use super::{Playback, ProjectEditor, Workbench, frames::Frame};
use crate::{menus, window_content_id};
use gpui_kit::{
    component::{
        ActiveTheme, WindowExt,
        dock::{DockPlacement, NodeId, PaneRef},
        input,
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
            cx.observe_in(&self.area, window, |this, _, window, cx| {
                if window_content_id(window, cx) == Some(cx.entity_id())
                    && let Some(owner) = this.registered_owner(window, cx)
                {
                    owner.update(cx, |workbench, cx| {
                        workbench.score_panel_layout_changed(cx);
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

    pub(super) fn registered_owner(&self, window: &Window, cx: &App) -> Option<Entity<Workbench>> {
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
        let mut playhead = None;
        if let Some(owner) = self.registered_owner(window, cx) {
            let workbench = owner.read(cx);
            playhead = workbench.dock_playhead(self.area.read(cx), cx);
            let route = FrameRoute {
                owner: self.owner.clone(),
                frame: window.window_handle(),
                root: cx.entity_id(),
            };
            body = route.bind(body, &owner, window, cx);
            body = body.on_action(cx.listener(|this, _: &crate::ToggleGroupZoom, window, cx| {
                this.toggle_local_zoom(window, cx)
            }));
        }
        let body = super::file_drop::follow_external_drags(super::file_drop::on_files(
            body,
            cx,
            |_, _, _, _| {},
        ))
        .child(
            div()
                .min_w_0()
                .min_h_0()
                .flex_1()
                .child(self.area.clone())
                .children(playhead),
        );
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

// GPUI's X11 backend reports repeats as fresh key-downs. Other backends
// supply is_held and may omit key-up for a system shortcut.
struct FollowPress {
    down: bool,
    _activation: Subscription,
}

#[cfg(test)]
pub(super) struct SimulateX11;
#[cfg(test)]
impl Global for SimulateX11 {}

/// Kit consumes edits in the focused buffer first, but bubbles an exhausted
/// stack (also read-only inputs). Only a settled editor may continue
/// into project history for that same field or object. Resolve
/// scope in the source window before forwarding to the owning workbench.
pub(super) fn project_key_bindings(
    mut body: Div,
    owner: Option<WeakEntity<Workbench>>,
    can_undo: bool,
    can_redo: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    fn dispatch(
        action: &dyn Action,
        owner: Option<&WeakEntity<Workbench>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if window.has_active_prompt() || window.has_active_dialog(cx) {
            return;
        }
        let in_input = window.has_focused_input(cx)
            || window
                .context_stack()
                .iter()
                .any(|context| context.contains("Input"));
        if in_input
            && !owner.and_then(WeakEntity::upgrade).is_some_and(|owner| {
                owner.read(cx).focused_text_history(
                    action.as_any().is::<crate::RedoProject>(),
                    window,
                    cx,
                )
            })
        {
            return;
        }
        if let Some(focus) = window.focused(cx) {
            focus.dispatch_action(action, window, cx);
        }
    }
    if can_undo {
        let owner = owner.clone();
        body = body.on_action(move |_: &input::Undo, window, cx| {
            dispatch(&crate::UndoProject, owner.as_ref(), window, cx)
        });
    }
    if can_redo {
        body = body.on_action(move |_: &input::Redo, window, cx| {
            dispatch(&crate::RedoProject, owner.as_ref(), window, cx)
        });
    }
    // KeyBinding actions run before key-down listeners and omit is_held.
    // Resolve text focus in this frame, before forwarding to the owner.
    let x11 = cx.compositor_name() == "X11";
    #[cfg(test)]
    let x11 = x11 || cx.has_global::<SimulateX11>();
    let pressed = x11.then(|| {
        window.use_keyed_state(
            "follow-press",
            cx,
            |window, cx: &mut Context<FollowPress>| FollowPress {
                down: false,
                _activation: cx.observe_window_activation(window, |press, window, _| {
                    if !window.is_window_active() {
                        press.down = false;
                    }
                }),
            },
        )
    });
    if let Some(press) = pressed.clone() {
        body = body.capture_key_up(move |event, _, cx| {
            if event.keystroke.key.eq_ignore_ascii_case("f") {
                press.update(cx, |press, _| press.down = false);
            }
        });
    }
    body.on_key_down(move |event: &KeyDownEvent, window, cx| {
        if !event.keystroke.key.eq_ignore_ascii_case("f") {
            return;
        }
        if let Some(press) = &pressed
            && press.update(cx, |press, _| std::mem::replace(&mut press.down, true))
        {
            return;
        }
        let modifiers = Modifiers {
            platform: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            shift: true,
            ..Default::default()
        };
        if !event.is_held && event.keystroke.modifiers == modifiers {
            dispatch(&crate::ToggleFollow, None, window, cx);
        }
    })
}

impl FrameRoute {
    pub(super) fn bind(
        &self,
        mut body: Div,
        owner: &Entity<Workbench>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        body = Workbench::settle_detached_properties_on_input(body, owner.downgrade());
        let owner = owner.read(cx);
        let project = match &owner.playback {
            Playback::Project(project) => Some(project.read(cx)),
            _ => None,
        };
        let (undo, redo) = owner.history_actions(project, cx);
        // Recent Projects carries its actual path. Route the action through the
        // owning workbench before prompting, just like the project picker.
        let route = self.clone();
        body = body.on_action(move |action: &crate::OpenRecentProject, window, cx| {
            if window.window_handle() == route.frame {
                route.defer(Box::new(action.clone()), cx);
            }
        });
        let actions = project_actions(owner, project, undo, redo, cx);
        body = project_key_bindings(body, Some(self.owner.clone()), undo, redo, window, cx);
        for action in actions {
            let route = self.clone();
            body = body.on_boxed_action(&*action, move |action, window, cx| {
                if window.window_handle() == route.frame {
                    route.defer(action.boxed_clone(), cx);
                }
            });
        }
        body
    }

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

fn project_actions(
    owner: &Workbench,
    project: Option<&ProjectEditor>,
    can_undo: bool,
    can_redo: bool,
    cx: &App,
) -> Vec<Box<dyn Action>> {
    use crate::{
        ApplyProject, CloseWindow, DiscardProject, NextMarker, OpenProject, PreviousMarker,
        RedoProject, ResetLayout, Rewind, SaveAsProject, SaveProject, ToggleBottomDock, ToggleCsd,
        ToggleFollow, ToggleLeftDock, ToggleLoop, ToggleRightDock, UndoProject,
    };

    // Keep the frame's enabled commands aligned with the workbench. The
    // workbench still rechecks availability on dispatch.
    let history = project.and_then(ProjectEditor::history);
    let pending = project.is_some_and(|p| p.pending(cx))
        || owner.opcode_draft(cx)
        || owner.midi_dirty(cx)
        || owner.auxiliary_draft(cx);
    let can_cue = project.is_some_and(|p| p.transport().is_some() && p.can_prepare_edit());
    let area = owner.area.read(cx);
    let mut actions: Vec<Box<dyn Action>> = vec![
        Box::new(OpenProject),
        Box::new(crate::PreviousProject),
        Box::new(crate::NextProject),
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

#[cfg(test)]
mod tests {
    use super::project_key_bindings;
    use gpui_kit::{
        self as gpui, AppContext, Context, Entity, EntityInputHandler, Focusable,
        InteractiveElement, IntoElement, ParentElement, Render, TestAppContext, Window,
        component::{
            self,
            input::{Input, InputState},
        },
        div,
    };

    struct Fields {
        search: Entity<InputState>,
        preview: Entity<InputState>,
    }

    impl Render for Fields {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            project_key_bindings(div(), None, true, true, window, cx)
                .on_action(|_: &crate::UndoProject, _, _| panic!("input undid project"))
                .on_action(|_: &crate::RedoProject, _, _| panic!("input redid project"))
                .child(Input::new(&self.search))
                .child(Input::new(&self.preview).readonly(true))
        }
    }

    #[gpui::test]
    fn empty_search_readonly_and_composing_inputs_never_reach_project_history(
        cx: &mut TestAppContext,
    ) {
        crate::test_support::init(cx);
        let mut fields = None;
        let (_, view) = cx.add_window_view(|window, cx| {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
            let preview = cx.new(|cx| InputState::new(window, cx).default_value("Preview"));
            fields = Some([preview.clone(), search.clone()]);
            let host = cx.new(|_| Fields { search, preview });
            component::Root::new(host, window, cx)
        });
        let [preview, search] = fields.unwrap();
        let shortcuts = if cfg!(target_os = "macos") {
            "cmd-z cmd-shift-z"
        } else {
            "ctrl-z ctrl-shift-z"
        };
        for field in [&preview, &search] {
            view.update(|window, cx| field.update(cx, |input, cx| input.focus(window, cx)));
            view.run_until_parked();
            view.update(|window, cx| {
                assert!(field.focus_handle(cx).is_focused(window));
                assert!(window.is_action_available(&crate::UndoProject, cx));
                assert!(window.is_action_available(&crate::RedoProject, cx));
            });
            view.simulate_keystrokes(shortcuts);
            view.run_until_parked();
        }
        view.update(|window, cx| {
            search.update(cx, |input, cx| {
                input.replace_and_mark_text_in_range(None, "あ", None, window, cx);
                assert!(input.is_composing());
            })
        });
        view.simulate_keystrokes(shortcuts);
        view.run_until_parked();
    }
}
