//! The dialog owns an isolated candidate. Only OK publishes its validated
//! sequence against the original document and revision.
mod fields;
#[cfg(test)]
use super::super::mixer_test::paint_measurement;
use super::super::{
    Playback, ProjectEditor, Workbench,
    bsb::{BsbSurface, CutSelection},
    files,
    mixer::{NewEffect, OpenEffect},
    orchestra::FinishField,
    registry::PanelKey,
};
use blue_data::project::{EffectEdit, MixerEdit, ProjectDocument, ProjectOperation};
use fields::{Action, Fields};
use gpui_kit::{
    component::{
        ActiveTheme, WindowExt,
        dialog::{DialogEntrance, DialogId},
    },
    *,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

const STALE: &str = "The project or Mixer changed. Cancel this draft and reopen the effect.";
const PENDING: &str = "Finish or cancel the other pending edit before applying this effect.";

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
    candidate: ProjectDocument,
    edits: Vec<EffectEdit>,
    content: Option<Content>,
}

enum Origin {
    Existing(OpenEffect),
    New(NewEffect),
}

struct Content {
    fields: Entity<Fields>,
    surface: Entity<BsbSurface>,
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
        Origin::New(request) => match document.new_effect_draft(&request.channel, request.tap) {
            Ok(draft) => draft,
            Err(error) => {
                files::alert(&error.to_string(), window, cx);
                return;
            }
        },
    };
    let initial = match candidate.effect_snapshot(&target) {
        Ok(effect) => effect,
        Err(error) => {
            files::alert(&error.to_string(), window, cx);
            return;
        }
    };
    let host = window.window_handle();
    let main = owner.entity_id() == root;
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
        candidate,
        edits: Vec::new(),
        content: None,
    });
    let surface = cx.new(|cx| {
        BsbSurface::definition(project, owner, target, host, draft.clone(), creating, cx)
    });
    let fields = cx.new(|cx| Fields::new(initial, surface.clone(), title, window, cx));
    draft.update(cx, |this, cx| {
        this.bind(surface, fields.clone(), window, cx)
    });
    let dialog_draft = draft.clone();
    let id = window.open_dialog(cx, move |dialog, window, cx| {
        let cancel = dialog_draft.clone();
        let closed = active.clone();
        let viewport = window.viewport_size();
        let header = if main {
            window.rem_size() * super::super::transport::Layout::new(window).height_rem()
        } else {
            px(0.)
        };
        let margin = cx.theme().spacing_tokens().lg;
        let height = (viewport.height * 0.82)
            .min((viewport.height - header - margin).max(viewport.height * 0.7));
        let top = ((viewport.height - height + header) * 0.5)
            .min(viewport.height - height - margin)
            .max(px(0.));
        dialog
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
            .on_cancel(move |_, _, cx| {
                let d = cancel.read(cx);
                !d.content
                    .as_ref()
                    .is_some_and(|c| c.fields.read(cx).is_composing(cx))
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
    paint_measurement::finish_draft(started);
}

impl Draft {
    pub(in crate::workbench) fn document(&self) -> &ProjectDocument {
        &self.candidate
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
            |this, _, action: &Action, win, cx| match action {
                Action::Cancel => this.close(win, cx),
                Action::Accept => this.accept(win, cx),
            },
        )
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
                this.error(STALE, cx);
            }
        })
        .detach();
        self.content = Some(Content {
            fields,
            surface,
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

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host == window.window_handle()
            && self.active.replace(false)
            && let Some(id) = self.dialog.take()
        {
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

    fn edit(&mut self, op: &ProjectOperation, window: &Window, cx: &mut Context<Self>) -> bool {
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
        let Some(content) = &self.content else {
            return false;
        };
        let mut steps = Vec::new();
        // A code edit can release a replacement before removing its widget.
        // Stage only that code. Port counts and other metadata are validated
        // against the original definition once, when the user clicks OK.
        if let Ok(snapshot) = self.candidate.effect_snapshot(target)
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
            target: target.clone(),
            edits: steps.clone(),
        };
        match self.candidate.submit(ProjectOperation::Mixer(request)) {
            Ok(Some(_)) => {
                self.edits.extend(steps);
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
            if !p.can_set_range(cx)
                || wb.arrangement_dirty(cx)
                || wb.mixer_editing(cx)
                || wb.effect_dirty(cx)
                || wb.property_draft(cx)
                || wb.score_editor_draft(cx)
                || wb.timeline_renaming(cx)
            {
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
}
