//! Modal edit buffers keep the authored clip and the undo branch untouched
//! until Apply validates the captured project, slot, and hosting frame.
use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        input::{Editor, EditorState, Input, InputState, Textarea, TextareaState},
    },
    prelude::FluentBuilder,
};

#[derive(Clone)]
pub(super) enum Seed {
    Scene(String),
    Clip(ClipsSlot, String),
    Text(ClipsSlot, String),
}

enum Fields {
    Metadata {
        name: Entity<TextareaState>,
        color: Entity<InputState>,
        original_name: String,
        original_color: String,
    },
    Text {
        input: Entity<EditorState>,
        original: String,
    },
}

struct Form {
    view: WeakEntity<Clips>,
    scope: Scope,
    seed: Seed,
    fields: Fields,
    dialog: Option<DialogId>,
    message: Option<String>,
    modal: Option<ModalLease>,
}

impl Clips {
    pub(super) fn open_form(
        &mut self,
        scope: Scope,
        seed: Seed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let metadata = |name: &str, color: &str, window: &mut Window, cx: &mut Context<Self>| {
            let name = cx.new(|cx| TextareaState::new(window, cx).default_value(name.to_owned()));
            let color = cx.new(|cx| InputState::new(window, cx).default_value(color.to_owned()));
            Fields::Metadata {
                original_name: name.read(cx).text().to_string(),
                original_color: color.read(cx).value().to_string(),
                name,
                color,
            }
        };
        let fields = match &seed {
            Seed::Scene(id) => {
                let Some(scene) = self
                    .snapshot
                    .as_ref()
                    .and_then(|view| view.scenes.iter().find(|s| &s.id == id))
                else {
                    return;
                };
                metadata(&scene.name, &scene.color, window, cx)
            }
            Seed::Clip(slot, clip_id) => {
                let Some(ClipsCellContent::Clip {
                    id, name, color, ..
                }) = self.cell(slot)
                else {
                    return;
                };
                if id != clip_id {
                    return;
                }
                metadata(name, color, window, cx)
            }
            Seed::Text(slot, clip_id) => {
                let Some(text) = self
                    .project
                    .read(cx)
                    .history()
                    .and_then(|h| h.document().clips_clip_text(slot, clip_id).ok())
                    .map(str::to_owned)
                else {
                    return;
                };
                Fields::Text {
                    input: cx.new(|cx| {
                        EditorState::new(window, cx)
                            .language(crate::csound::LANGUAGE)
                            .line_number(true)
                            .soft_wrap(false)
                            .default_value(text.clone())
                    }),
                    original: text,
                }
            }
        };
        let restore = self.target_focus.clone();
        let focus = match &fields {
            Fields::Metadata { name, .. } => name.focus_handle(cx),
            Fields::Text { input, .. } => input.focus_handle(cx),
        };
        let wide = matches!(seed, Seed::Text(..));
        let view = cx.weak_entity();
        let Some(form) = self.modal.open(&owner, window, cx, |modal, _| Form {
            view,
            scope,
            seed,
            fields,
            dialog: None,
            message: None,
            modal: Some(modal),
        }) else {
            return;
        };
        let child = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let restore = restore.clone();
            let cancel = child.clone();
            let closed = child.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(if wide { 650. } else { 410. })
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.93))
                .rounded(unit(8.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, cx| !cancel.read(cx).composing(cx))
                .on_close(move |_, window, cx| {
                    if let Some(view) = closed.read(cx).view.upgrade()
                        && view.read(cx).owns_frame(window, cx)
                    {
                        window.focus(&restore, cx);
                    }
                })
                .child(child.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(id));
        window.focus(&focus, cx);
    }
}

impl Form {
    fn title(&self) -> &'static str {
        match self.seed {
            Seed::Scene(_) => "Edit Scene",
            Seed::Clip(..) => "Edit Clip",
            Seed::Text(..) => "Edit Clip Score",
        }
    }

    fn composing(&self, cx: &App) -> bool {
        match &self.fields {
            Fields::Metadata { name, color, .. } => {
                name.read(cx).is_composing() || color.read(cx).is_composing()
            }
            Fields::Text { input, .. } => input.read(cx).is_composing(),
        }
    }

    fn edit(&self, cx: &App) -> Result<Option<ClipsEdit>, String> {
        match &self.fields {
            Fields::Metadata {
                name,
                color,
                original_name,
                original_color,
            } => {
                let name = name.read(cx).text().to_string();
                let color = color.read(cx).value().to_string();
                let name = (name != *original_name).then_some(name);
                let color = (color != *original_color).then_some(color);
                if name.is_none() && color.is_none() {
                    return Ok(None);
                }
                if name.as_ref().is_some_and(|name| name.trim().is_empty()) {
                    return Err("Enter a name.".into());
                }
                if color.as_ref().is_some_and(|color| {
                    color.len() != 7
                        || !color.starts_with('#')
                        || !color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                }) {
                    return Err("Use a color in #RRGGBB format.".into());
                }
                Ok(Some(match &self.seed {
                    Seed::Scene(scene_id) => ClipsEdit::UpdateScene {
                        scene_id: scene_id.clone(),
                        name,
                        color,
                    },
                    Seed::Clip(slot, clip_id) => ClipsEdit::UpdateClip {
                        slot: slot.clone(),
                        clip_id: clip_id.clone(),
                        name,
                        color,
                        mode: None,
                    },
                    Seed::Text(..) => unreachable!("text editor owns a multiline input"),
                }))
            }
            Fields::Text { input, original } => {
                let text = input.read(cx).value().to_string();
                let Seed::Text(slot, clip_id) = &self.seed else {
                    unreachable!("score text has a clip address");
                };
                Ok((text != *original).then(|| ClipsEdit::SetClipText {
                    slot: slot.clone(),
                    clip_id: clip_id.clone(),
                    text,
                }))
            }
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        let result = self.edit(cx).and_then(|edit| {
            let view = self.view.upgrade().filter(|view| view.read(cx).current(&self.scope, window, cx))
                .ok_or("The project changed. Copy any text to keep, then reopen this editor.")?;
            if let Some(edit) = edit
                && !view.update(cx, |view, cx| view.act(&self.scope, Action::Edit(edit), window, cx))
            {
                let project = view.read(cx).project.read(cx);
                if !project.message.is_empty() {
                    return Err(project.message.clone());
                }
                return Err("The edit could not be applied. Check the name and color or finish the pending edit.".into());
            }
            Ok(())
        });
        match result {
            Ok(()) => self.close(window, cx),
            Err(message) => {
                self.message = Some(message);
                cx.notify();
            }
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(view) = self
            .view
            .upgrade()
            .filter(|view| view.read(cx).owns_frame(window, cx))
        {
            let panel = view.read(cx);
            let focus = if panel.selected.is_some() {
                panel.target_focus.clone()
            } else {
                panel.focus.clone()
            };
            window.focus(&focus, cx);
        }
    }
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title();
        let control = |label, input: &Entity<InputState>| {
            div().flex().flex_col().gap(unit(4.)).child(label).child(
                Input::new(input)
                    .aria_label(label)
                    .w_full()
                    .blue_text(TextRole::Body),
            )
        };
        div()
            .id("clips-edit-dialog")
            .debug_selector(|| "clips-edit-dialog".into())
            .aria_label(title)
            .flex()
            .flex_col()
            .gap(unit(14.))
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .blue_text(TextRole::Title2)
                    .child(title),
            )
            .map(|form| match &self.fields {
                Fields::Metadata { name, color, .. } => form
                    .child(
                        div().flex().flex_col().gap(unit(4.)).child("Name").child(
                            Textarea::new(name)
                                .aria_label("Name")
                                .h(unit(58.))
                                .w_full()
                                .blue_text(TextRole::Body),
                        ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "clips-edit-color".into())
                            .child(control("Color", color)),
                    ),
                Fields::Text { input, .. } => form.child(
                    div()
                        .debug_selector(|| "clips-score-text".into())
                        .h(crate::window_frame::dialog_height(
                            unit(240.)
                                .to_pixels(window.rem_size())
                                .min(window.viewport_size().height * 0.50),
                            unit(200.),
                            window,
                        ))
                        .child(
                            Editor::new(input)
                                .aria_label("Clip score")
                                .blue_text(TextRole::Body),
                        ),
                ),
            })
            .when_some(self.message.clone(), |form, message| {
                form.child(div().text_color(rgb(palette::DANGER)).child(message))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        Button::new("clips-edit-cancel")
                            .blue_label("Cancel")
                            .on_click(cx.listener(|form, _, window, cx| {
                                if !form.composing(cx) {
                                    form.close(window, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new("clips-edit-save")
                            .debug_selector(|| "clips-edit-save".into())
                            .primary()
                            .blue_label("Save")
                            .on_click(cx.listener(|form, _, window, cx| form.apply(window, cx))),
                    ),
            )
    }
}
