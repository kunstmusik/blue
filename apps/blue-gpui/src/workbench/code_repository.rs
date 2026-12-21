//! One modal owns a detached profile draft. Only Save publishes it.
mod insert;
mod tree;
mod view;

#[cfg(test)]
mod tests;

use crate::{
    csound,
    style::{palette, unit},
};
use blue_host::code_repository::{Content, Node, Profile, ROOT_ID, Snapshot};
use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        input::{EditorState, TabSize, TextareaState},
    },
    *,
};
use std::{cell::Cell, collections::HashSet, rc::Rc};

pub(super) use insert::{InsertSnippet, choose, offer};

struct Editor {
    insertion: Option<insert::Insertion>,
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
    error: Option<String>,
    dialog: Option<DialogId>,
    discard_prompt: Option<DialogId>,
    focus: FocusHandle,
}

pub(super) fn show(window: &mut Window, cx: &mut App) -> Option<AnyWeakEntity> {
    open(None, window, cx).map(|view| view.into_any().downgrade())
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
    if window.has_active_dialog(cx) {
        return None;
    }
    let editor = cx.new(|cx| Editor {
        insertion,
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
        pending: true,
        error: None,
        dialog: None,
        discard_prompt: None,
        focus: cx.focus_handle(),
    });
    let body = editor.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let accept = body.downgrade();
        let cancel = body.downgrade();
        let closed = body.downgrade();
        let viewport = window.viewport_size();
        dialog
            .centered()
            .entrance(DialogEntrance::None)
            .w(unit(900.)
                .to_pixels(window.rem_size())
                .min(viewport.width * 0.94))
            .h(unit(576.)
                .to_pixels(window.rem_size())
                .min(viewport.height * 0.90))
            .min_h_0()
            .p_0()
            .gap_0()
            .rounded(unit(8.))
            .bg(rgb(palette::POPOVER))
            .border_color(rgb(palette::SURFACE_EDGE))
            .close_button(false)
            .overlay_closable(false)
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
        editor.focus.focus(window, cx);
        editor.load(window, cx);
    });
    Some(editor)
}

impl Editor {
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending = true;
        self.error = None;
        let configured = self.profile.clone();
        let worker = cx.background_executor().spawn(async move {
            let profile = configured.map_or_else(Profile::electron, Ok)?;
            let snapshot = profile.load()?;
            Ok::<_, blue_host::code_repository::Error>((profile, snapshot))
        });
        cx.spawn_in(window, async move |editor, cx| {
            let result = worker.await;
            let _ = cx.update(|_, cx| {
                let _ = editor.update(cx, |editor, cx| {
                    if editor.dialog.is_none() {
                        return;
                    }
                    editor.pending = false;
                    match result {
                        Ok((profile, snapshot)) => {
                            editor.profile = Some(profile);
                            editor.root = Some(snapshot.root.clone());
                            editor.baseline = Some(snapshot);
                        }
                        Err(error) => editor.error = Some(error.to_string()),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.insertion.is_some() || self.pending || !self.settle(cx) || !self.dirty {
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
        self.pending = true;
        self.error = None;
        let worker = cx
            .background_executor()
            .spawn(async move { profile.save(&baseline, &root) });
        cx.spawn_in(window, async move |editor, cx| {
            let result = worker.await;
            let _ = cx.update(|window, cx| {
                let _ = editor.update(cx, |editor, cx| {
                    if editor.dialog.is_none() {
                        return;
                    }
                    editor.pending = false;
                    match result {
                        Ok(saved) => {
                            editor.baseline = Some(saved);
                            editor.refresh_dirty();
                            // A queued input may arrive before readonly is rendered. Keep
                            // it in the editor and let the author save it separately.
                            if editor.field_text(cx) == submitted_text && !editor.composing(cx) {
                                editor.close(window, cx);
                            }
                        }
                        Err(error) => editor.error = Some(error.to_string()),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Closing during discovery is safe. An explicit save owns publication
        // until it finishes, and active IME input belongs to the field.
        if self.dialog.is_none()
            || self.discard_prompt.is_some()
            || (self.pending && self.baseline.is_some())
            || self.composing(cx)
        {
            return;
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
        self.discard_prompt = Some(window.open_dialog(cx, move |dialog, window, _| {
            let owner = owner.clone();
            let prompt = prompt.clone();
            let text = text.clone();
            let answer = move |discard: bool, window: &mut Window, cx: &mut App| {
                let Some(id) = prompt.get() else { return };
                let _ = owner.update(cx, |editor, cx| {
                    if editor.discard_prompt != Some(id) {
                        return;
                    }
                    editor.discard_prompt = None;
                    window.close_dialog_by_id(id, cx);
                    if discard && !editor.composing(cx) && editor.field_text(cx) == text {
                        editor.close(window, cx);
                    }
                    cx.notify();
                });
            };
            let cancel = answer.clone();
            let keep = answer.clone();
            dialog
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(420.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.90))
                .bg(rgb(palette::POPOVER))
                .title("Discard Unsaved Changes?")
                .close_button(false)
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    cancel(false, window, cx);
                    false
                })
                .child("Discard unsaved changes to the Code Repository?")
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap(unit(8.))
                        .child(
                            Button::new("code-repository-keep-editing")
                                .debug_selector(|| "code-repository-keep-editing".into())
                                .track_focus(&focus)
                                .label("Keep Editing")
                                .on_click(move |_, window, cx| keep(false, window, cx)),
                        )
                        .child(
                            Button::new("code-repository-discard")
                                .debug_selector(|| "code-repository-discard".into())
                                .danger()
                                .label("Discard Changes")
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
            window.close_dialog_by_id(id, cx);
        }
    }

    fn field_text(&self, cx: &App) -> (Option<SharedString>, Option<SharedString>) {
        (
            self.name.as_ref().map(|name| name.read(cx).value()),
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
        self.name
            .as_ref()
            .is_some_and(|name| name.read(cx).is_composing())
            || self
                .code
                .as_ref()
                .is_some_and(|code| code.read(cx).is_composing())
    }

    fn changed(&self, cx: &App) -> bool {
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
