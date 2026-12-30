//! The dialog owns an isolated candidate. Only OK publishes its validated
//! sequence against the original document and revision.
mod fields;
mod opcodes;
#[cfg(test)]
use super::super::mixer_test::paint_measurement;
use super::super::{
    Playback, ProjectEditor, Workbench,
    bsb::{BsbSurface, CutSelection},
    files,
    mixer::{NewEffect, OpenEffect},
    opcodes::OpcodePanel,
    orchestra::FinishField,
    registry::PanelKey,
};
use blue_data::project::{EffectEdit, MixerEdit, MixerPatch, ProjectDocument, ProjectOperation};
use fields::{Action, Fields};
use gpui_kit::{
    component::{
        WindowExt,
        dialog::{DialogEntrance, DialogId},
    },
    *,
};
use std::{
    cell::Cell,
    collections::HashMap,
    convert::Infallible,
    path::{Path, PathBuf},
    rc::Rc,
};

const STALE: &str = "The project or Mixer changed. Cancel this draft and reopen the effect.";
const PENDING: &str = "Finish or cancel the other pending edit before applying this effect.";

// The dialog builder owns this marker. Forced removal also retires its
// callbacks if the toolkit skips the interactive on_close handler.
struct DialogLifetime(Rc<Cell<bool>>);

impl Drop for DialogLifetime {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

pub(in crate::workbench) struct Draft {
    owner: WeakEntity<Workbench>,
    project: Entity<ProjectEditor>,
    origin: Origin,
    target: String,
    root: EntityId,
    project_path: Option<PathBuf>,
    host: AnyWindowHandle,
    active: Rc<Cell<bool>>,
    dialog: Option<DialogId>,
    discard: crate::workbench::drafts::discard::DiscardPrompt,
    candidate: ProjectDocument,
    edits: Vec<EffectEdit>,
    opcode_handles: HashMap<String, String>,
    removing_opcode: bool,
    content: Option<Content>,
}

enum Origin {
    Existing(OpenEffect),
    New(NewEffect),
}

struct Content {
    fields: Entity<Fields>,
    surface: Entity<BsbSurface>,
    opcodes: Entity<OpcodePanel>,
    in_interface: bool,
}

pub(in crate::workbench) fn open(
    owner: WeakEntity<Workbench>,
    project: Entity<ProjectEditor>,
    origin: OpenEffect,
    window: &mut Window,
    cx: &mut App,
) {
    open_draft(owner, project, Origin::Existing(origin), window, cx);
}

pub(in crate::workbench) fn open_new(
    owner: WeakEntity<Workbench>,
    project: Entity<ProjectEditor>,
    origin: NewEffect,
    window: &mut Window,
    cx: &mut App,
) {
    open_draft(owner, project, Origin::New(origin), window, cx);
}

fn open_draft(
    owner: WeakEntity<Workbench>,
    project: Entity<ProjectEditor>,
    origin: Origin,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(root) = crate::window_content_id(window, cx) else {
        return;
    };
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(history) = project.read(cx).history() else {
        return;
    };
    let document = history.document();
    #[cfg(test)]
    let started = paint_measurement::start_draft();
    let (candidate, target) = match &origin {
        Origin::Existing(request) => (document.clone(), request.target.clone()),
        Origin::New(request) => {
            let modern = crate::settings::default_udo_style(cx)
                == blue_data::project::ProjectOpcodeStyle::Modern;
            match document.new_effect_draft_with_style(&request.channel, request.tap, modern) {
                Ok(draft) => draft,
                Err(error) => {
                    files::alert(&error.to_string(), window, cx);
                    return;
                }
            }
        }
    };
    let initial = match candidate.effect_snapshot(&target) {
        Ok(effect) => effect,
        Err(error) => {
            files::alert(&error.to_string(), window, cx);
            return;
        }
    };
    let initial_opcodes = match candidate.effect_opcode_state(&target) {
        Ok(state) => state,
        Err(error) => {
            files::alert(&error.to_string(), window, cx);
            return;
        }
    };
    let host = window.window_handle();
    let project_path = project.read(cx).path().map(Path::to_path_buf);
    let creating = matches!(&origin, Origin::New(_));
    let title = if creating {
        "New Effect"
    } else {
        "Edit Effect Definition"
    };
    let active = Rc::new(Cell::new(true));
    let draft = cx.new(|_| Draft {
        owner: owner.clone(),
        project: project.clone(),
        origin,
        target: target.clone(),
        root,
        project_path,
        host,
        active: active.clone(),
        dialog: None,
        discard: Default::default(),
        candidate,
        edits: Vec::new(),
        opcode_handles: HashMap::new(),
        removing_opcode: false,
        content: None,
    });
    let opcodes = cx.new(|cx| {
        OpcodePanel::new_effect(
            project.clone(),
            initial_opcodes,
            draft.entity_id(),
            host,
            root,
            active.clone(),
            cx,
        )
    });
    let surface = cx.new(|cx| {
        BsbSurface::definition(project, owner, target, host, draft.clone(), creating, cx)
    });
    let fields = cx.new(|cx| {
        Fields::new(
            initial,
            draft.downgrade(),
            surface.clone(),
            opcodes.clone(),
            title,
            window,
            cx,
        )
    });
    draft.update(cx, |this, cx| {
        this.bind(surface, fields.clone(), opcodes, window, cx)
    });
    let dialog_draft = draft.clone();
    let lifetime = DialogLifetime(active.clone());
    let id = window.open_dialog(cx, move |dialog, window, _cx| {
        let _lifetime = &lifetime;
        let cancel = dialog_draft.clone();
        let closed = active.clone();
        let viewport = window.viewport_size();
        // This is a window-wide modal, including in a detached Mixer. Center
        // it in the viewport even when the transport wraps to a second row.
        let height = crate::window_frame::dialog_height(viewport.height * 0.82, px(0.), window);
        let pad = gpui_kit::component::window_paddings(window);
        let top = (viewport.height - pad.top - pad.bottom - height) * 0.5;
        crate::style::dialog(dialog)
            .margin_top(top)
            .entrance(DialogEntrance::None)
            .w((viewport.width * 0.88).min(window.rem_size() * 80.))
            .h(height)
            .p_0()
            .gap_0()
            .rounded(crate::style::unit(8.))
            .bg(rgb(crate::style::palette::PANEL_HEADER))
            .border_color(rgba(crate::style::palette::MENU_BORDER))
            .close_button(false)
            // Let buttons, code editors and BSB controls handle Enter first.
            // Escape bubbles to Fields after inline edits and selection.
            .keyboard(false)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, window, cx| {
                cancel.update(cx, |draft, cx| draft.dismiss(window, cx));
                false
            })
            .on_close(move |_, _, _| closed.set(false))
            // The editor already manages its own scrollable canvas and code.
            // Keep the footer inside the dialog when the design canvas is tall.
            .content({
                let fields = fields.clone();
                move |content, _, _| content.min_h_0().child(fields.clone())
            })
    });
    draft.update(cx, |this, _| this.dialog = Some(id));
    #[cfg(test)]
    cx.set_global(TestLastDraft(draft.downgrade()));
    #[cfg(test)]
    paint_measurement::finish_draft(started);
}

impl Draft {
    pub(in crate::workbench) fn document(&self) -> &ProjectDocument {
        &self.candidate
    }

    pub(in crate::workbench) fn target(&self) -> &str {
        &self.target
    }

    pub(in crate::workbench) fn current(&self, window: &Window, cx: &App) -> bool {
        if !self.active.get()
            || self.dialog.is_none()
            || self.host != window.window_handle()
            || self.project.read(cx).path() != self.project_path.as_deref()
            || crate::window_content_id(window, cx) != Some(self.root)
        {
            return false;
        }
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        let Some(pane) = owner.pane_for(PanelKey::Mixer, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        owner.active_panel(id, cx)
            && owner.mixer.as_ref().is_some_and(|view| {
                let panel = view.read(cx);
                let host = owner.panel_window(id, cx);
                match &self.origin {
                    Origin::Existing(request) => request.current(panel, host, cx),
                    Origin::New(request) => request.current(panel, host, cx),
                }
            })
    }

    fn bind(
        &mut self,
        surface: Entity<BsbSurface>,
        fields: Entity<Fields>,
        opcodes: Entity<OpcodePanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            &surface,
            window,
            |this, _, op: &ProjectOperation, win, cx| {
                this.edit(op, win, cx);
            },
        )
        .detach();
        cx.subscribe_in(&surface, window, |this, _, cut: &CutSelection, win, cx| {
            if this.edit(&cut.0, win, cx) {
                cut.publish(cx);
            }
        })
        .detach();
        cx.subscribe_in(
            &surface,
            window,
            |this, source, event: &FinishField, win, cx| {
                if source.read(cx).field_id() == Some(event.0) {
                    this.settle(win, cx);
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &fields,
            window,
            |this, fields, action: &Action, win, cx| match action {
                Action::Cancel => this.dismiss(win, cx),
                Action::Accept => this.accept(win, cx),
                // Stage a new signature before the author writes its first
                // caller. Rejection retains the text and still leaves Code
                // accessible to release an old reference.
                Action::LeftOpcode
                    if this.current(win, cx)
                        && !this.removing_opcode
                        && !this.previewing_opcode(cx)
                        && !fields.read(cx).in_udo() =>
                {
                    this.settle_opcode(win, cx);
                }
                Action::StageOpcode if this.can_edit_opcodes(win, cx) => {
                    this.settle_opcode(win, cx);
                }
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(&opcodes, window, Self::on_opcode_event)
            .detach();
        cx.observe_in(&fields, window, |this, fields, win, cx| {
            let Some(content) = this.content.as_mut() else {
                return;
            };
            let was = std::mem::replace(&mut content.in_interface, fields.read(cx).in_interface());
            if was && !content.in_interface {
                let surface = content.surface.clone();
                if this.settle(win, cx) {
                    surface.update(cx, |s, cx| s.dock_changed(None, cx));
                }
            }
        })
        .detach();
        cx.observe_in(&self.project, window, |this, _, win, cx| {
            if this.active.get() && !this.current(win, cx) {
                if let Some(content) = &this.content {
                    content.opcodes.update(cx, |panel, cx| {
                        panel.invalidate_effect(win, cx);
                    });
                }
                this.error(STALE, cx);
            }
        })
        .detach();
        self.content = Some(Content {
            fields,
            surface,
            opcodes,
            in_interface: true,
        });
    }

    fn error(&self, message: impl Into<String>, cx: &mut App) {
        if let Some(content) = &self.content {
            content
                .fields
                .update(cx, |f, cx| f.set_error(message.into(), cx));
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(dialog), Some(content)) = (self.dialog, &self.content) else {
            return;
        };
        if window.active_dialog(cx) != Some(dialog)
            || self.previewing_opcode(cx)
            || content.fields.read(cx).is_composing(cx)
        {
            return;
        }
        if self.edits.is_empty()
            && !content.fields.read(cx).changed(cx)
            && !content.surface.read(cx).pending_field(cx)
            && !content.opcodes.read(cx).dirty(cx)
        {
            self.close(window, cx);
            return;
        }
        let revision = self.candidate.revision();
        self.discard.ask(
            dialog,
            "Discard changes to this effect?",
            window,
            cx,
            move |draft, window, cx| {
                if draft.dialog == Some(dialog)
                    && draft.candidate.revision() == revision
                    && draft
                        .content
                        .as_ref()
                        .is_some_and(|c| !c.fields.read(cx).is_composing(cx))
                {
                    draft.close(window, cx);
                }
            },
        );
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host == window.window_handle()
            && self.active.replace(false)
            && let Some(id) = self.dialog.take()
        {
            if let Some(content) = &self.content {
                content.opcodes.update(cx, |view, cx| {
                    view.set_effect_tab(false, window, cx);
                });
            }
            self.discard.close(window, cx);
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(in crate::workbench) fn settle(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.current(window, cx) {
            self.error(STALE, cx);
            return false;
        }
        let Some(content) = &self.content else {
            return false;
        };
        let surface = content.surface.clone();
        let Some(id) = surface.read(cx).field_id() else {
            return true;
        };
        let edit = surface.update(cx, |s, cx| {
            s.prepare_definition_field(&self.candidate, window, cx)
        });
        match edit {
            Err(message) => {
                self.error(message, cx);
                return false;
            }
            Ok(Some(op)) if !self.edit(&op, window, cx) => return false,
            _ => {}
        }
        if surface.read(cx).field_id() == Some(id) {
            surface.update(cx, |s, cx| s.cancel_field(cx));
        }
        true
    }

    fn edit(&mut self, op: &ProjectOperation, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ProjectOperation::Mixer(patch) = op else {
            return false;
        };
        let MixerEdit::EditEffect { target, edits } = &patch.op else {
            return false;
        };
        if target != &self.target || !self.current(window, cx) {
            self.error(STALE, cx);
            return false;
        }
        if !self.stage_effect_edits(patch, edits, cx) {
            return false;
        }
        if let Some(content) = &self.content
            && let Ok(state) = self.candidate.effect_opcode_state(&self.target)
        {
            content
                .opcodes
                .update(cx, |view, cx| view.refresh_effect(state, window, cx));
        }
        true
    }

    fn stage_effect_edits(
        &mut self,
        patch: &MixerPatch,
        edits: &[EffectEdit],
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(content) = &self.content else {
            return false;
        };
        let mut steps = Vec::new();
        // A code edit can release a replacement before removing its widget.
        // Stage only that code. Port counts and other metadata are validated
        // against the original definition once, when the user clicks OK.
        if let Ok(snapshot) = self.candidate.effect_snapshot(&self.target)
            && let Some(code) = content.fields.read(cx).changed_code(&snapshot.code, cx)
        {
            steps.push(EffectEdit::Definition {
                code,
                name: snapshot.name,
                inputs: snapshot.inputs,
                outputs: snapshot.outputs,
                modern: snapshot.modern,
                comments: snapshot.comments,
            });
        }
        steps.extend_from_slice(edits);
        let mut request = patch.clone();
        request.op = MixerEdit::EditEffect {
            target: self.target.clone(),
            edits: steps.clone(),
        };
        match self.candidate.submit(ProjectOperation::Mixer(request)) {
            Ok(Some(_)) => {
                self.edits.extend(steps.into_iter().map(|mut step| {
                    if let EffectEdit::Opcode { edit } = &mut step {
                        let Ok(()) = edit.map_target(|id| {
                            Ok::<_, Infallible>(
                                self.opcode_handles
                                    .get(id)
                                    .map_or_else(|| id.to_owned(), Clone::clone),
                            )
                        });
                    }
                    step
                }));
                cx.notify();
                true
            }
            Ok(None) => true,
            Err(e) => {
                self.error(e.to_string(), cx);
                false
            }
        }
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.removing_opcode || self.previewing_opcode(cx) {
            return;
        }
        if !self.settle(window, cx) {
            return;
        }
        let Some(content) = &self.content else { return };
        let definition = match content.fields.read(cx).definition(cx) {
            Ok(value) => value,
            Err(message) => {
                self.error(message, cx);
                return;
            }
        };
        let fields = content.fields.clone();
        if !self.settle_opcode(window, cx) {
            fields.update(cx, |fields, cx| fields.reveal_udo(window, cx));
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let mut edits = self.edits.clone();
        edits.push(definition);
        let edit = match &self.origin {
            Origin::Existing(_) => MixerEdit::EditEffect {
                target: self.target.clone(),
                edits,
            },
            Origin::New(request) => MixerEdit::AddEffect {
                channel: request.channel.clone(),
                tap: request.tap,
                edits,
            },
        };
        let op = ProjectOperation::Mixer(history.document().mixer_patch(edit));
        let result = owner.update(cx, |wb, cx| {
            let Playback::Project(project) = &wb.playback else {
                return Err(STALE);
            };
            if project != &self.project || !wb.owns_project_window(window, cx) {
                return Err(STALE);
            }
            let p = project.read(cx);
            if !p.can_set_range(cx) || wb.competing_project_draft(cx) || wb.timeline_renaming(cx) {
                return Err(PENDING);
            }
            Ok(wb.apply_project_command(op.into(), window, cx))
        });
        match result {
            Ok(true) => {
                self.close(window, cx);
                if let Origin::New(request) = &self.origin
                    && let Some(mixer) = owner.read(cx).mixer.clone()
                {
                    mixer.update(cx, |panel, cx| {
                        panel.follow_insert_creation(&request.channel, request.tap, window, cx);
                    });
                }
            }
            Ok(false) => self.error(
                "Could not apply this effect. Check the definition and try again.",
                cx,
            ),
            Err(message) => self.error(message, cx),
        }
    }

    fn previewing_opcode(&self, cx: &App) -> bool {
        self.content
            .as_ref()
            .is_some_and(|content| content.opcodes.read(cx).preview_visible())
    }
}

#[cfg(test)]
pub(in crate::workbench) fn test_last_draft(cx: &App) -> Option<Entity<Draft>> {
    cx.try_global::<TestLastDraft>()
        .and_then(|last| last.0.upgrade())
}

#[cfg(test)]
struct TestLastDraft(WeakEntity<Draft>);

#[cfg(test)]
impl Global for TestLastDraft {}

#[cfg(test)]
impl Draft {
    pub(in crate::workbench) fn code_editor_for_test(
        &self,
        cx: &App,
    ) -> Entity<gpui_kit::component::input::EditorState> {
        self.content
            .as_ref()
            .unwrap()
            .fields
            .read(cx)
            .code_for_test()
    }

    pub(in crate::workbench) fn apply_edit_for_test(
        &mut self,
        edits: Vec<EffectEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let op = ProjectOperation::Mixer(self.candidate.mixer_patch(MixerEdit::EditEffect {
            target: self.target.clone(),
            edits,
        }));
        self.edit(&op, window, cx)
    }
}
