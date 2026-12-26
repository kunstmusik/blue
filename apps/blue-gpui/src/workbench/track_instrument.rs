//! Track instrument editor windows, one per Track. Each shows the Orchestra's
//! editors for its Track's instrument and belongs to one Workbench, outside
//! the restorable dock layout.
use super::{
    Orchestra, Playback, Workbench,
    frame_actions::FrameRoute,
    frames,
    library_transfer::{self, Transfer},
    listeners,
    orchestra::{BeginField, FinishField},
};
use crate::project::{Command, ProjectEditor};
use blue_data::project::{LayerEdit, ProjectOperation};
use blue_host::libraries::LibraryType;
use gpui_kit::{
    component::{ActiveTheme, WindowExt},
    *,
};
use std::collections::BTreeMap;

mod apply;
pub(super) use apply::Apply;

/// What the Track header asks of the Workbench.
pub(super) enum TrackInstrumentRequest {
    Open(String),
    Copy(String),
    Cut(String),
    /// A new or pasted instrument for a Track of `document`.
    Change {
        document: String,
        track: String,
        edit: LayerEdit,
    },
}

#[derive(Default)]
pub(super) struct Interfaces {
    pub(super) session_id: u64,
    pending: BTreeMap<String, u64>,
    next: u64,
    open: BTreeMap<String, Instance>,
}

struct Instance {
    handle: AnyWindowHandle,
    content: EntityId,
    frame: Entity<TrackInstrumentFrame>,
    view: Entity<Orchestra>,
    /// Which of the Track's instruments the view was built for.
    revision: u64,
    _listeners: Vec<Subscription>,
}

impl Interfaces {
    pub(super) fn set_session_id(&mut self, id: u64) {
        self.session_id = id;
    }

    pub(super) fn control_windows(&self) -> impl Iterator<Item = AnyWindowHandle> + '_ {
        self.open.values().map(|slot| slot.handle)
    }

    pub(super) fn contains(&self, handle: AnyWindowHandle, root: EntityId) -> bool {
        self.open
            .values()
            .any(|slot| slot.handle == handle && slot.content == root)
    }

    pub(super) fn handle(&self, track: &str) -> Option<AnyWindowHandle> {
        Some(self.open.get(track)?.handle)
    }

    pub(super) fn views(&self) -> impl Iterator<Item = (&String, &Entity<Orchestra>)> {
        self.open.iter().map(|(track, slot)| (track, &slot.view))
    }

    pub(super) fn reset(&mut self, cx: &mut App) {
        self.pending.clear();
        if self.session_id != 0 {
            crate::window_layout::clear_session_editor_bounds(self.session_id, cx);
        }
        for (_, slot) in std::mem::take(&mut self.open) {
            release(&slot.view, cx);
            frames::remove_frame(slot.handle, slot.content, cx);
        }
    }
}

fn release(view: &Entity<Orchestra>, cx: &mut App) {
    view.update(cx, |view, cx| {
        view.cancel_track_apply(cx);
        view.cancel_blue_x7_gesture(cx);
        view.python_test_host_changed(None, cx);
    });
    let surface = view.read(cx).surface.clone();
    surface.update(cx, |surface, cx| surface.cancel(cx));
}

const FINISH_FIELD: &str = "Finish the pending edit or press Escape in its field first.";

const PENDING_CLOSE: &str = "Apply adds only this Track instrument’s text to the project. Discard drops only this instrument’s edits. Other drafts stay open.";

fn window_title(name: &str) -> String {
    let name = if name.is_empty() {
        "Track Instrument"
    } else {
        name
    };
    format!("{name} - Track Instrument Editor")
}

impl Workbench {
    #[cfg(test)]
    pub(super) fn track_instrument_handle(&self, track: &str) -> Option<AnyWindowHandle> {
        Some(self.track_editors.open.get(track)?.handle)
    }

    pub(super) fn track_instrument_view(&self, track: &str) -> Option<&Entity<Orchestra>> {
        Some(&self.track_editors.open.get(track)?.view)
    }

    pub(super) fn owns_track_instrument(&self, track: &str, window: &Window, cx: &App) -> bool {
        self.track_editors.open.get(track).is_some_and(|slot| {
            slot.handle == window.window_handle()
                && crate::window_content_id(window, cx) == Some(slot.content)
        })
    }

    pub(super) fn owns_track_window(&self, window: &Window, cx: &App) -> bool {
        crate::window_content_id(window, cx)
            .is_some_and(|id| self.track_editors.contains(window.window_handle(), id))
    }

    /// Whether `window` shows the instrument editor of a Track, or for `None`
    /// the Orchestra panel.
    pub(super) fn owns_instrument_host(
        &self,
        track: Option<&str>,
        window: &Window,
        cx: &App,
    ) -> bool {
        match track {
            Some(track) => self.owns_track_instrument(track, window, cx),
            None => super::orchestra::owns_panel(self, window, cx),
        }
    }

    pub(super) fn track_instrument_request(
        &mut self,
        request: &TrackInstrumentRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (track, cut) = match request {
            TrackInstrumentRequest::Open(track) => {
                return self.open_track_instrument(track, window, cx);
            }
            TrackInstrumentRequest::Change {
                document,
                track,
                edit,
            } => {
                if self.settle_for_track_change(window, cx) {
                    self.change_track_instrument(document, track, edit.clone(), window, cx);
                }
                return;
            }
            TrackInstrumentRequest::Copy(track) => (track, false),
            TrackInstrumentRequest::Cut(track) => (track, true),
        };
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        // What is copied must be what the editors show. Unapplied text stays
        // unapplied, and only Copy runs beside it. An open field or UDO draft
        // cannot be committed then, so it holds Copy back too.
        if cut || !project.read(cx).pending(cx) {
            if !self.settle_for_track_change(window, cx) {
                return;
            }
        } else if self.competing_project_draft(cx) || self.arrangement_editing(cx) {
            return super::files::alert(FINISH_FIELD, window, cx);
        }
        let editor = project.read(cx);
        let Some(document) = editor.document() else {
            return;
        };
        let Some(row) = document.track_instrument_target(track) else {
            return;
        };
        let id = document.document_id().to_owned();
        let copy = match editor.track_instrument_copy(track, cx) {
            Ok(xml) => Transfer::detached(LibraryType::Instrument, row.name, xml)
                .restrict_project_paste(id.clone()),
            Err(error) => return super::files::alert(&error.to_string(), window, cx),
        };
        // Keep the clipboard as it was unless the instrument left.
        if cut && !self.change_track_instrument(&id, track, LayerEdit::ClearInstrument, window, cx)
        {
            return;
        }
        library_transfer::copy(copy, cx);
    }

    /// Commit unfinished fields anywhere, and say what keeps one open.
    fn settle_for_track_change(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.settle_timeline_edits(window, cx) || !self.project_accepts_editor_edits(window, cx)
        {
            return false;
        }
        if self.competing_project_draft(cx) {
            super::files::alert(FINISH_FIELD, window, cx);
            return false;
        }
        true
    }

    fn change_track_instrument(
        &mut self,
        document: &str,
        track: &str,
        edit: LayerEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let Some(current) = project.read(cx).document() else {
            return false;
        };
        if current.document_id() != document {
            return false;
        }
        let patch = current.layer_patch(track.to_owned(), edit);
        self.apply_project_command(ProjectOperation::Layer(patch).into(), window, cx)
    }

    pub(super) fn open_track_instrument(
        &mut self,
        track: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.track_editors.pending.contains_key(track) {
            return;
        }
        if let Some(slot) = self.track_editors.open.get(track) {
            let content = slot.content;
            if slot
                .handle
                .update(cx, |_, win, cx| {
                    if crate::window_content_id(win, cx) != Some(content) {
                        return false;
                    }
                    win.activate_window();
                    true
                })
                .unwrap_or(false)
            {
                return;
            }
            self.close_track_editor(track, cx);
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let Some(row) = project
            .read(cx)
            .document()
            .and_then(|document| document.track_instrument_target(track))
        else {
            return;
        };
        let project = project.clone();
        let title = window_title(&row.name);
        let display = window.display(cx).map(|d| d.id());
        let scale = f32::from(window.rem_size()) / 16.;
        let available = window
            .display(cx)
            .map(|d| d.bounds().size)
            .unwrap_or_else(|| window.viewport_size());
        let initial = size(
            px(1000. * scale).min(available.width - px(32.)),
            px(760. * scale).min(available.height - px(80.)),
        );
        let session_id = self.track_editors.session_id;
        let (window_bounds, target_display) = crate::window_layout::session_editor_bounds(
            session_id,
            crate::window_layout::SessionEditorKind::TrackInstrument,
            track,
            cx,
        )
        .map(|saved| {
            let (bounds, disp) = crate::window_layout::restore_session_editor_bounds(
                &saved,
                initial,
                crate::window_layout::bounds::MIN_FRAME_SIZE,
                cx,
            );
            (WindowBounds::Windowed(bounds), disp)
        })
        .unwrap_or_else(|| {
            (
                WindowBounds::Windowed(Bounds::centered(display, initial, cx)),
                display,
            )
        });
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(title.clone().into()),
                ..Default::default()
            }),
            window_bounds: Some(window_bounds),
            display_id: target_display,
            is_resizable: true,
            ..Default::default()
        };
        self.track_editors.next += 1;
        let token = self.track_editors.next;
        let key = track.to_owned();
        self.track_editors.pending.insert(key.clone(), token);
        if !project.update(cx, |project, cx| {
            project.open_track_instrument(&key, window, cx)
        }) {
            self.track_editors.pending.remove(&key);
            return;
        }
        let owner = cx.weak_entity();
        let main = self.main_window;
        let (id, source) = (key.clone(), project.clone());
        let open = gpui_kit::open_window(options, cx, move |win, cx| {
            crate::window_frame::set_title(win, cx, &title);
            cx.new(|cx| TrackInstrumentFrame::new(owner, source, session_id, id, initial, win, cx))
        });
        cx.spawn(async move |owner, cx| {
            let result = open.await;
            cx.update(|cx| {
                let accepted = frames::with_main(&owner, main, cx, |this, window, cx| {
                    if this.track_editors.pending.get(&key) != Some(&token) {
                        return false;
                    }
                    this.track_editors.pending.remove(&key);
                    let (handle, frame) = match &result {
                        Ok(pair) => pair,
                        Err(e) => {
                            super::files::alert(
                                &format!("Cannot open the Track instrument editor. {e}"),
                                window,
                                cx,
                            );
                            project.update(cx, |p, cx| p.close_track_instrument(&key, cx));
                            return false;
                        }
                    };
                    let view = frame.read(cx).view.clone();
                    let listeners = this.listen_track(&view, *handle, window, cx);
                    let revision = project
                        .read(cx)
                        .document()
                        .map_or(0, |d| d.track_instrument_revision(&key));
                    this.track_editors.open.insert(
                        key.clone(),
                        Instance {
                            handle: *handle,
                            content: frame.entity_id(),
                            frame: frame.clone(),
                            view,
                            revision,
                            _listeners: listeners,
                        },
                    );
                    this.sync_track_editors(window, cx);
                    cx.notify();
                    true
                });
                if accepted != Some(true)
                    && let Ok((handle, frame)) = result
                {
                    frames::remove_frame(handle, frame.entity_id(), cx);
                }
            })
        })
        .detach();
    }

    fn close_track_editor(&mut self, track: &str, cx: &mut Context<Self>) {
        self.track_editors.pending.remove(track);
        if let Some(slot) = self.track_editors.open.remove(track) {
            release(&slot.view, cx);
            let (handle, id) = (slot.handle, slot.content);
            cx.defer(move |cx| frames::remove_frame(handle, id, cx));
        }
        if let Playback::Project(project) = &self.playback {
            project.update(cx, |project, cx| project.close_track_instrument(track, cx));
        }
    }

    /// Commit the unfinished fields of one editor, from its own window so
    /// that whatever refuses them is explained there.
    pub(super) fn settle_track_window(
        &mut self,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((track, view)) = self.track_editor_in(handle) else {
            return false;
        };
        let opcodes = view.read(cx).opcodes.clone();
        self.settle_instrument_view(Some(&track), &view, window, cx)
            && (!opcodes.read(cx).dirty(cx) || self.settle_opcodes(window, cx))
    }

    fn track_editor_in(&self, handle: AnyWindowHandle) -> Option<(String, Entity<Orchestra>)> {
        self.track_editors
            .open
            .iter()
            .find(|(_, slot)| slot.handle == handle)
            .map(|(track, slot)| (track.clone(), slot.view.clone()))
    }

    // Starting a prompt advances the project epoch even on Cancel. Leave
    // revision-bound drafts in other frames with their original owner.
    fn allow_track_close(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.project_has_modal(window, cx) {
            super::files::alert(
                "Finish or cancel the open project dialog before closing the Track editor.",
                window,
                cx,
            );
            return false;
        }
        self.allow_publication(super::EditOwner::TrackText, window, cx)
    }

    /// The window's own close button or shortcut, once its fields are
    /// settled. Text not yet applied is kept until the user decides about it.
    pub(super) fn close_track_window(
        &mut self,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((track, view)) = self.track_editor_in(handle) else {
            return;
        };
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        if !project.read(cx).track_instrument_pending(&track, cx) {
            self.close_track_editor(&track, cx);
            self.update_edited(window, cx);
            return;
        }
        if !self.allow_track_close(window, cx) {
            return;
        }
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        let main = self.main_window;
        let source = view.entity_id();
        let Ok(answer) = handle.update(cx, |_, win, cx| {
            win.prompt(
                PromptLevel::Warning,
                "Close with pending instrument edits?",
                Some(PENDING_CLOSE),
                // AppKit initially focuses the last non-cancel choice for Space.
                &["Cancel", "Discard", "Apply"],
                cx,
            )
        }) else {
            project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
            return;
        };
        // The project owns the prompt even if its native window disappears.
        // Release it on every reply, then check the original frame and editor.
        cx.spawn(async move |owner, cx| {
            let answer = answer.await;
            cx.update(|cx| {
                if !project.update(cx, |p, cx| p.finish_prompt(snapshot, cx))
                    || !matches!(answer, Ok(1 | 2))
                {
                    return;
                }
                frames::with_main(&owner, main, cx, |this, window, cx| {
                    if !matches!(&this.playback, Playback::Project(active) if active == &project)
                        || this
                            .track_instrument_view(&track)
                            .is_none_or(|view| view.entity_id() != source)
                        || !handle
                            .update(cx, |_, win, cx| this.owns_track_instrument(&track, win, cx))
                            .unwrap_or(false)
                        || !this.allow_track_close(window, cx)
                    {
                        return;
                    }
                    if matches!(answer, Ok(2))
                        && !this.run_prepared_project_command(
                            Command::ApplyTrack(&track),
                            super::EditOwner::TrackText,
                            window,
                            cx,
                        )
                    {
                        return;
                    }
                    this.close_track_editor(&track, cx);
                    this.update_edited(window, cx);
                });
            })
        })
        .detach();
    }

    /// Close editors whose Track or instrument is gone, and rebuild one whose
    /// instrument was replaced.
    pub(super) fn sync_track_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_saved = crate::window_layout::has_session_editor_bounds(
            self.track_editors.session_id,
            crate::window_layout::SessionEditorKind::TrackInstrument,
            cx,
        );
        if self.track_editors.open.is_empty() && self.track_editors.pending.is_empty() && !has_saved
        {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        if project.read(cx).history().is_none() {
            self.track_editors.reset(cx);
            return;
        }
        if has_saved {
            let candidates = crate::window_layout::session_editor_targets(
                self.track_editors.session_id,
                crate::window_layout::SessionEditorKind::TrackInstrument,
                cx,
            );
            if let Some(document) = project.read(cx).document() {
                let stale: Vec<String> = candidates
                    .into_iter()
                    .filter(|track| document.track_instrument_target(track).is_none())
                    .collect();
                for track in stale {
                    crate::window_layout::clear_session_editor_target(
                        self.track_editors.session_id,
                        crate::window_layout::SessionEditorKind::TrackInstrument,
                        &track,
                        cx,
                    );
                }
            }
        }
        let tracks: Vec<String> = self
            .track_editors
            .open
            .keys()
            .chain(self.track_editors.pending.keys())
            .cloned()
            .collect();
        for track in tracks {
            let Some(document) = project.read(cx).document() else {
                return;
            };
            let Some(row) = document.track_instrument_target(&track) else {
                crate::window_layout::clear_session_editor_target(
                    self.track_editors.session_id,
                    crate::window_layout::SessionEditorKind::TrackInstrument,
                    &track,
                    cx,
                );
                self.close_track_editor(&track, cx);
                continue;
            };
            let revision = document.track_instrument_revision(&track);
            let Some(slot) = self.track_editors.open.get(&track) else {
                continue;
            };
            let (handle, content, frame) = (slot.handle, slot.content, slot.frame.clone());
            let replaced = slot.revision != revision;
            if replaced {
                release(&slot.view, cx);
                let owner = cx.weak_entity();
                let view = cx
                    .new(|cx| Orchestra::editing(project.clone(), owner, Some(track.clone()), cx));
                frame.update(cx, |frame, cx| {
                    frame.view = view.clone();
                    cx.notify();
                });
                let listeners = self.listen_track(&view, handle, window, cx);
                let slot = self.track_editors.open.get_mut(&track).unwrap();
                (slot.view, slot.revision, slot._listeners) = (view, revision, listeners);
            }
            let title = window_title(&row.name);
            cx.defer(move |cx| {
                _ = handle.update(cx, |_, win, cx| {
                    if crate::window_content_id(win, cx) == Some(content) {
                        if replaced {
                            win.close_all_dialogs(cx);
                        }
                        crate::window_frame::set_title(win, cx, &title);
                    }
                });
            });
        }
    }

    fn listen_track(
        &mut self,
        view: &Entity<Orchestra>,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let surface = view.read(cx).surface.clone();
        let opcodes = view.read(cx).opcodes.clone();
        let Some(track) = view.read(cx).track.clone() else {
            return Vec::new();
        };
        let mut dirty = false;
        let mut listeners = vec![
            listeners::listen_in(
                cx,
                &surface,
                handle,
                |this, _, cut: &super::bsb::CutSelection, window, cx| {
                    this.cut_instrument_widgets(cut, window, cx);
                },
            ),
            listeners::listen_in(
                cx,
                view,
                handle,
                |this, view, request: &BeginField, window, cx| {
                    this.begin_instrument_field(view, request, window, cx);
                },
            ),
            listeners::listen_in(
                cx,
                view,
                handle,
                |this, view, request: &FinishField, window, cx| {
                    this.finish_instrument_field(view, request, window, cx);
                },
            ),
            listeners::listen_in(
                cx,
                view,
                handle,
                |this, _, op: &ProjectOperation, window, cx| {
                    this.instrument_operation(op, window, cx);
                },
            ),
            Self::observe_main(cx, view, window, move |this, view, window, cx| {
                let next = view.read(cx).field_dirty(cx);
                if dirty != next {
                    dirty = next;
                    this.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ];
        listeners.extend(self.bind_track_apply(view, handle, cx));
        listeners.extend(self.bind_track_opcodes(&opcodes, track, handle, window, cx));
        listeners
    }
}

pub(super) struct TrackInstrumentFrame {
    owner: WeakEntity<Workbench>,
    view: Entity<Orchestra>,
    focus: FocusHandle,
    session_id: u64,
    track: String,
    geometry: crate::window_layout::bounds::Geometry,
    reset_rev: u64,
    reset_resize: crate::window_layout::ResetResize,
    _bounds_subs: Vec<Subscription>,
}

impl TrackInstrumentFrame {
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
                crate::window_layout::SessionEditorKind::TrackInstrument,
                self.track.clone(),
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
        let scale = f32::from(window.rem_size()) / 16.;
        let available = window
            .display(cx)
            .map(|d| d.bounds().size)
            .unwrap_or_else(|| window.viewport_size());
        let default = size(
            px(1000. * scale).min(available.width - px(32.)),
            px(760. * scale).min(available.height - px(80.)),
        );
        self.reset_resize.start(default, window, cx);
        self.geometry.refresh(window, cx);
    }

    fn refresh_commands(&mut self, win: &mut Window, cx: &mut Context<Self>) {
        if let Some(owner) = self.owner.upgrade()
            && owner.read(cx).owns_track_window(win, cx)
        {
            if win.is_window_active() && cfg!(any(test, target_os = "macos")) {
                crate::menus::sync_native(owner.read(cx).playback_checks(cx), cx);
            }
            cx.notify();
        }
    }

    fn new(
        owner: WeakEntity<Workbench>,
        project: Entity<ProjectEditor>,
        session_id: u64,
        track: String,
        requested: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let route = FrameRoute {
            owner: owner.clone(),
            frame: window.window_handle(),
            root: cx.entity_id(),
        };
        window.on_window_should_close(cx, move |win, cx| {
            if crate::window_content_id(win, cx) != Some(route.root)
                || route.owner.upgrade().is_none()
            {
                return true;
            }
            // As for effect windows: close after this callback returns.
            let route = route.clone();
            cx.spawn(async move |cx| {
                cx.update(move |cx| route.defer(Box::new(crate::CloseWindow), cx));
            })
            .detach();
            false
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let view = cx.new(|cx| Orchestra::editing(project, owner.clone(), Some(track.clone()), cx));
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
                && let Some(owner) = this.owner.upgrade()
                && owner.read(cx).owns_track_window(win, cx)
            {
                owner.update(cx, |wb, cx| wb.select_for_control(win.window_handle(), cx));
            }
        };
        cx.observe_window_activation(window, activate).detach();
        cx.defer_in(window, activate);
        let geometry = crate::window_layout::bounds::Geometry::new(window, Some(requested), cx);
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
            view,
            focus,
            session_id,
            track,
            geometry,
            reset_rev,
            reset_resize: Default::default(),
            _bounds_subs: bounds_subs,
        }
    }
}

impl Render for TrackInstrumentFrame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .debug_selector(|| "track-instrument-editor".into());
        let route = FrameRoute {
            owner: self.owner.clone(),
            frame: window.window_handle(),
            root: cx.entity_id(),
        };
        if let Some(owner) = self.owner.upgrade() {
            body = route.bind(body, owner.read(cx), cx);
        }
        crate::window_frame::frame(
            body.child(div().flex_1().min_w_0().min_h_0().child(self.view.clone())),
            move |window, cx| route.close(window, cx),
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests;
