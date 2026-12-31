//! One modal owns a detached profile draft and scoped repository operations.
mod capture;
mod exchange;
mod files;
mod insert;
pub(crate) mod opcodes;
mod tree;
mod view;

#[cfg(test)]
pub(in crate::workbench) mod tests;

use crate::style::BlueButton;
use crate::style::DialogButton;
use crate::{
    csound,
    style::{palette, unit},
};
use blue_host::code_repository::{Content, Error, Node, Profile, ROOT_ID, Snapshot};
use exchange::{Job, Work};
use gpui_kit::{
    component::{
        WindowExt,
        button::Button,
        dialog::DialogId,
        input::{EditorState, TabSize, TextareaState},
    },
    *,
};
use std::{cell::Cell, collections::HashSet, rc::Rc};

pub(super) use insert::{InsertSnippet, choose, offer};
pub(crate) use opcodes::scan::install as install_opcode_scan;

struct Editor {
    insertion: Option<insert::Insertion>,
    capture: Option<capture::Capture>,
    frame: EntityId,
    profile: Option<Profile>,
    baseline: Option<Snapshot>,
    root: Option<Node>,
    selected: String,
    collapsed: HashSet<String>,
    name: Option<Entity<TextareaState>>,
    code: Option<Entity<EditorState>>,
    subscriptions: Vec<Subscription>,
    dirty: bool,
    serial: u64,
    pending: bool,
    job: Option<Job>,
    recovery: Option<Recovery>,
    generation: u64,
    notice: Option<String>,
    error: Option<String>,
    dialog: Option<DialogId>,
    discard_prompt: Option<DialogId>,
    focus: FocusHandle,
}

enum Recovery {
    NeedsReload,
    Saved(Snapshot),
}

pub(super) fn show(window: &mut Window, cx: &mut App) -> Option<AnyWeakEntity> {
    open(None, window, cx).map(|view| view.into_any().downgrade())
}

pub(super) fn show_new_snippet(
    code: String,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyWeakEntity> {
    #[cfg(not(test))]
    let profile = None;
    #[cfg(test)]
    let profile = Some(cx.try_global::<tests::SnippetProfile>()?.0.clone());
    open_with(profile, None, Some(code), window, cx).map(|view| view.into_any().downgrade())
}

fn open(profile: Option<Profile>, window: &mut Window, cx: &mut App) -> Option<Entity<Editor>> {
    open_in_mode(profile, None, window, cx)
}

fn open_in_mode(
    profile: Option<Profile>,
    insertion: Option<insert::Insertion>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Editor>> {
    open_with(profile, insertion, None, window, cx)
}

fn open_with(
    profile: Option<Profile>,
    insertion: Option<insert::Insertion>,
    new_snippet: Option<String>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Editor>> {
    #[cfg(test)]
    if new_snippet.is_some() && profile.is_none() {
        return None;
    }
    if window.has_active_dialog(cx) {
        return None;
    }
    let frame = crate::window_content_id(window, cx)?;
    let capturing = new_snippet.is_some();
    let title = if capturing {
        "Add to Code Repository"
    } else if insertion.is_some() {
        "Insert Code Repository Snippet"
    } else {
        "Code Repository Editor"
    };
    let editor = cx.new(|cx| Editor {
        insertion,
        capture: None,
        frame,
        profile,
        baseline: None,
        root: None,
        selected: ROOT_ID.into(),
        collapsed: HashSet::new(),
        name: None,
        code: None,
        subscriptions: Vec::new(),
        dirty: false,
        serial: 0,
        pending: false,
        job: None,
        recovery: None,
        generation: 0,
        notice: None,
        error: None,
        dialog: None,
        discard_prompt: None,
        focus: cx.focus_handle(),
    });
    let body = editor.clone();
    let id = window.open_dialog(cx, move |dialog, window, cx| {
        let accept = body.downgrade();
        let cancel = body.downgrade();
        let closed = body.downgrade();
        let viewport = window.viewport_size();
        let rem = window.rem_size();
        let width = unit(if capturing { 760. } else { 900. })
            .to_pixels(rem)
            .min(viewport.width * 0.94);
        let show_close = !body.read(cx).publication_pending()
            && crate::style::dialog_close_fits(title, width, window, cx);
        crate::style::dialog(dialog)
            .title(title)
            .centered()
            .w(width)
            .h(crate::window_frame::dialog_height(
                if capturing {
                    (viewport.height * 0.72)
                        .max(unit(420.).to_pixels(window.rem_size()))
                        .min(viewport.height * 0.90)
                } else {
                    unit(576.)
                        .to_pixels(window.rem_size())
                        .min(viewport.height * 0.90)
                },
                px(0.),
                window,
            ))
            .min_h_0()
            .pb_0()
            .gap_0()
            // Kit routes its title-bar Close through the guarded Cancel callback.
            // During publication only the disabled footer Cancel remains.
            .close_button(show_close)
            .on_ok(move |_, window, cx| {
                let _ = accept.update(cx, |editor, cx| editor.insert_snippet(window, cx));
                false
            })
            .on_cancel(move |_, window, cx| {
                let _ = cancel.update(cx, |editor, cx| editor.dismiss(window, cx));
                false
            })
            .on_close(move |_, _, cx| {
                let closed = closed.clone();
                cx.defer(move |cx| {
                    let _ = closed.update(cx, |editor, _| {
                        editor.dialog = None;
                        editor.insertion = None;
                        editor.clear_job();
                    });
                });
            })
            .content({
                let body = body.clone();
                move |content, _, _| content.min_h_0().p_0().child(body.clone())
            })
    });
    editor.update(cx, |editor, cx| {
        editor.dialog = Some(id);
        if let Some(code) = new_snippet {
            editor.setup_capture(code, window, cx);
        }
        editor.focus.focus(window, cx);
        editor.load(exchange::Load::Open, window, cx);
    });
    Some(editor)
}

impl Editor {
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.capture.is_some() {
            self.save_capture(window, cx);
            return;
        }
        if self.insertion.is_some() || self.recovery.is_some() || !self.settle(cx) || !self.dirty {
            return;
        }
        let (Some(profile), Some(baseline), Some(root)) = (
            self.profile.clone(),
            self.baseline.clone(),
            self.root.clone(),
        ) else {
            return;
        };
        let submitted_text = self.field_text(cx);
        let Some(ticket) = self.begin(Work::Save, window, cx) else {
            return;
        };
        let worker = cx
            .background_executor()
            .spawn(async move { profile.save(&baseline, &root) });
        cx.spawn_in(window, async move |editor, cx| {
            let result = worker.await;
            exchange::with_job(&editor, &ticket, cx, |editor, window, cx| {
                editor.clear_job();
                match result {
                    Ok(saved) => {
                        editor.baseline = Some(saved);
                        editor.refresh_dirty();
                        // A queued input may arrive before readonly is rendered.
                        if editor.field_text(cx) == submitted_text && !editor.composing(cx) {
                            editor.close(window, cx);
                        }
                    }
                    Err(error) => editor.report_error(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Closing during discovery is safe. An explicit save owns publication
        // until it finishes, and active IME input belongs to the field.
        if self.dialog.is_none()
            || self.discard_prompt.is_some()
            || self.publication_pending()
            || self.composing(cx)
        {
            return;
        }
        // A close request abandons a read-only refresh or picker before
        // prompting about the draft. Its delayed reply can never publish.
        if self.pending {
            self.clear_job();
        }
        if self.insertion.is_some() || !self.changed(cx) {
            self.close(window, cx);
            return;
        }

        let owner = cx.weak_entity();
        let text = self.field_text(cx);
        let keep_focus = cx.focus_handle();
        let focus = keep_focus.clone();
        let prompt_id = Rc::new(Cell::new(None));
        let prompt = prompt_id.clone();
        let capturing = self.capture.is_some();
        let destination = self
            .capture
            .as_ref()
            .and_then(|capture| capture.destination(cx));
        self.discard_prompt = Some(window.open_dialog(cx, move |dialog, window, cx| {
            let owner = owner.clone();
            let prompt = prompt.clone();
            let text = text.clone();
            let destination = destination.clone();
            let answer = move |discard: bool, window: &mut Window, cx: &mut App| {
                let Some(id) = prompt.get() else { return };
                let _ = owner.update(cx, |editor, cx| {
                    if editor.discard_prompt != Some(id) {
                        return;
                    }
                    editor.discard_prompt = None;
                    window.close_dialog_by_id(id, cx);
                    if discard
                        && !editor.composing(cx)
                        && editor.field_text(cx) == text
                        && editor
                            .capture
                            .as_ref()
                            .and_then(|capture| capture.destination(cx))
                            == destination
                    {
                        editor.close(window, cx);
                    }
                    cx.notify();
                });
            };
            let cancel = answer.clone();
            let keep = answer.clone();
            crate::style::dialog(dialog)
                .centered()
                .w(unit(420.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.90))
                .title("Discard Unsaved Changes?")
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    cancel(false, window, cx);
                    false
                })
                .child(div().text_color(rgb(crate::style::palette::MUTED)).child(
                    crate::style::measured(if capturing {
                        "Discard the unsaved changes to this snippet?"
                    } else {
                        "Discard unsaved changes to the Code Repository?"
                    }),
                ))
                .pb_0()
                .footer(
                    crate::style::inset_dialog_footer()
                        .child(
                            Button::new("code-repository-keep-editing")
                                .debug_selector(|| "code-repository-keep-editing".into())
                                .track_focus(&focus)
                                .dialog_cancel(cx)
                                .blue_label("Keep Editing")
                                .on_click(move |_, window, cx| keep(false, window, cx)),
                        )
                        .child(
                            Button::new("code-repository-discard")
                                .debug_selector(|| "code-repository-discard".into())
                                .dialog_danger(cx)
                                .blue_label("Discard Changes")
                                .on_click(move |_, window, cx| answer(true, window, cx)),
                        ),
                )
        }));
        prompt_id.set(self.discard_prompt);
        keep_focus.focus(window, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            self.insertion = None;
            self.clear_job();
            window.close_dialog_by_id(id, cx);
        }
    }

    fn field_text(&self, cx: &App) -> (Option<SharedString>, Option<SharedString>) {
        (
            self.capture
                .as_ref()
                .map(|capture| capture.name.read(cx).value())
                .or_else(|| self.name.as_ref().map(|name| name.read(cx).value())),
            self.code.as_ref().map(|code| code.read(cx).value()),
        )
    }

    fn settle(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pending || self.discard_prompt.is_some() || self.composing(cx) {
            return false;
        }
        let current = self
            .root
            .as_ref()
            .and_then(|root| root.find(&self.selected));
        let name = self.name.as_ref().zip(current).and_then(|(name, current)| {
            let value = name.read(cx).value();
            (value.as_ref() != current.name).then(|| {
                value
                    .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
                    .to_owned()
            })
        });
        if name.as_ref().is_some_and(String::is_empty) {
            self.error = Some("Enter a name for this item.".into());
            cx.notify();
            return false;
        }
        if let Some(node) = self
            .root
            .as_mut()
            .and_then(|root| root.find_mut(&self.selected))
        {
            if let Some(name) = name {
                node.name = name;
            }
            if let (Content::Snippet(code), Some(editor)) = (&mut node.content, &self.code) {
                *code = editor.read(cx).value().to_string();
            }
        }
        self.refresh_dirty();
        true
    }

    fn composing(&self, cx: &App) -> bool {
        self.capture
            .as_ref()
            .is_some_and(|capture| capture.name.read(cx).is_composing())
            || self
                .name
                .as_ref()
                .is_some_and(|name| name.read(cx).is_composing())
            || self
                .code
                .as_ref()
                .is_some_and(|code| code.read(cx).is_composing())
    }

    fn changed(&self, cx: &App) -> bool {
        if let Some(capture) = &self.capture {
            return capture.changed(self.field_text(cx), cx);
        }
        let Some(selected) = self
            .root
            .as_ref()
            .and_then(|root| root.find(&self.selected))
        else {
            return self.dirty;
        };
        self.dirty
            || self
                .name
                .as_ref()
                .is_some_and(|name| name.read(cx).value().as_ref() != selected.name)
            || self
                .code
                .as_ref()
                .is_some_and(|code| match &selected.content {
                    Content::Snippet(value) => code.read(cx).value().as_ref() != value,
                    _ => false,
                })
    }

    fn refresh_dirty(&mut self) {
        self.dirty = self
            .root
            .as_ref()
            .zip(self.baseline.as_ref())
            .is_some_and(|(root, baseline)| *root != baseline.root);
    }

    fn select(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.root.as_ref().and_then(|root| root.find(&id)) else {
            return;
        };
        self.name = None;
        self.subscriptions.clear();
        self.code = match &node.content {
            Content::Snippet(value) => {
                let code = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .language(csound::LANGUAGE)
                        .line_number(true)
                        .soft_wrap(false)
                        .tab_size(TabSize {
                            tab_size: 4,
                            hard_tabs: true,
                        })
                        .default_value(value.clone())
                });
                self.subscriptions
                    .push(cx.observe(&code, |_, _, cx| cx.notify()));
                Some(code)
            }
            _ => None,
        };
        self.selected = id;
        cx.notify();
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.name {
            input.read(cx).focus_handle(cx).focus(window, cx);
            return;
        }
        let Some(node) = self
            .root
            .as_ref()
            .and_then(|root| root.find(&self.selected))
            .filter(|node| node.id != ROOT_ID)
        else {
            return;
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .default_value(node.name.clone())
        });
        self.subscriptions
            .push(cx.observe(&input, |_, _, cx| cx.notify()));
        input.read(cx).focus_handle(cx).focus(window, cx);
        self.name = Some(input);
        cx.notify();
    }
}
