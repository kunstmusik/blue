//! Window-local dialogs for Csound text utilities.

mod conversion;
mod options_file;

#[cfg(test)]
mod tests;

use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    style::{palette, unit},
    window_content_id,
};
use gpui_kit::{
    component::{
        Disableable, Size as InputSize, WindowExt,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::{Dialog, DialogEntrance, DialogId},
        input::{Editor, EditorState, TabSize},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder,
    *,
};
use options_file::OptionsFile;
use std::{path::PathBuf, sync::Arc};

const CONVERTER_TITLE: &str = "FTable Converter";
const OPTIONS_TITLE: &str = ".csound7rc Editor";
// Electron's app-field token for tool dialog editors.
const TOOL_FIELD: u32 = 0x12122a;

/// Scratch editors live with the workbench. Only the modal owns its dialog ID.
#[derive(Clone)]
pub(super) struct ConverterDraft {
    input: Entity<EditorState>,
    output: Entity<EditorState>,
}

pub(super) fn converter(
    draft: &mut Option<ConverterDraft>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyWeakEntity> {
    let host = tool_host(window, cx)?;
    let draft = draft.get_or_insert_with(|| ConverterDraft {
        input: new_editor("e.g. f 1 0 1024 10 1", window, cx),
        output: new_editor("gi_ ftgen 0, 0, 1024, 10, 1", window, cx),
    });
    let view = cx.new(|_| Converter {
        host,
        dialog: None,
        draft: draft.clone(),
        error: None,
    });
    let content = view.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let cancel = content.clone();
        shell(dialog, CONVERTER_TITLE, window)
            .on_cancel(move |_, _, cx| !cancel.read(cx).composing(cx))
            .content({
                let content = content.clone();
                move |body, _, _| body.min_h_0().flex_1().child(content.clone())
            })
    });
    view.update(cx, |view, _| view.dialog = Some(id));
    Some(view.into_any().downgrade())
}

pub(super) fn options(window: &mut Window, cx: &mut App) -> Option<AnyWeakEntity> {
    open_options(options_file::configured_path(), window, cx)
        .map(|view| view.into_any().downgrade())
}

fn open_options(
    path: std::io::Result<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Options>> {
    let host = tool_host(window, cx)?;
    let (path, state) = match path {
        Ok(path) => (Some(path), OptionsState::Loading),
        Err(error) => (None, OptionsState::Unreadable(error.to_string())),
    };
    let view = cx.new(|cx| Options {
        host,
        dialog: None,
        editor: new_editor(
            "Csound runtime configuration flags (e.g. -m0 -d)",
            window,
            cx,
        ),
        state,
        path,
    });
    let content = view.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let cancel = content.clone();
        shell(dialog, OPTIONS_TITLE, window)
            .on_cancel(move |_, _, cx| cancel.read(cx).can_dismiss(cx))
            .content({
                let content = content.clone();
                move |body, _, _| body.min_h_0().flex_1().child(content.clone())
            })
    });
    view.update(cx, |view, cx| {
        view.dialog = Some(id);
        view.load(window, cx);
    });
    Some(view)
}

#[derive(Clone, Copy)]
struct ToolHost {
    window: AnyWindowHandle,
    root: EntityId,
}

impl ToolHost {
    fn owns(self, window: &Window, cx: &App) -> bool {
        self.window == window.window_handle() && window_content_id(window, cx) == Some(self.root)
    }
}

fn tool_host(window: &mut Window, cx: &mut App) -> Option<ToolHost> {
    let root = window_content_id(window, cx)?;
    (!window.has_active_dialog(cx)).then(|| ToolHost {
        root,
        window: window.window_handle(),
    })
}

fn shell(dialog: Dialog, title: &'static str, window: &Window) -> Dialog {
    let viewport = window.viewport_size();
    crate::style::dialog(dialog)
        .title(title)
        .centered()
        .entrance(DialogEntrance::None)
        .w(unit(700.)
            .to_pixels(window.rem_size())
            .min(viewport.width * 0.9))
        .h(crate::window_frame::dialog_height(
            viewport.height * 0.75,
            px(0.),
            window,
        ))
        .min_h_0()
        .p(unit(16.))
        .gap(unit(12.))
        .rounded(unit(8.))
        .bg(rgb(palette::POPOVER))
        .border_color(rgba(palette::MENU_BORDER))
        .text_color(rgb(palette::EMPHASIS))
        .on_ok(|_, _, _| false)
}

fn new_editor(placeholder: &'static str, window: &mut Window, cx: &mut App) -> Entity<EditorState> {
    cx.new(|cx| {
        EditorState::new(window, cx)
            .line_number(false)
            .soft_wrap(true)
            .tab_size(TabSize {
                tab_size: 4,
                hard_tabs: true,
            })
            .placeholder(placeholder)
    })
}

fn field(label: &str, editor: &Entity<EditorState>, readonly: bool) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE).opacity(0.3))
        .bg(rgb(TOOL_FIELD))
        .p(unit(8.))
        .child(
            Editor::new(editor)
                .aria_label(label.to_owned())
                .readonly(readonly)
                .appearance(false)
                .bordered(false)
                .h(relative(1.))
                .blue_text(TextRole::Body)
                .bg(rgb(TOOL_FIELD)),
        )
}

pub(super) fn button(id: &'static str, label: &'static str, accent: bool, cx: &App) -> Button {
    let fill = if accent {
        rgb(palette::PRIMARY).opacity(0.20)
    } else {
        rgb(palette::SURFACE)
    };
    Button::new(id)
        .debug_selector(move || id.into())
        .custom(
            ButtonCustomVariant::new(cx)
                .color(fill.into())
                .foreground(rgb(palette::FOREGROUND).into())
                .hover(rgb(palette::BUTTON_HOVER).into())
                .active(rgb(palette::BUTTON_HOVER).into()),
        )
        .bg(fill)
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE).opacity(0.4))
        .rounded_md()
        .h(unit(28.))
        .px(unit(12.))
        .py_0()
        .blue_text(TextRole::Body)
        .blue_label(label)
}

fn body() -> Div {
    div()
        .size_full()
        .min_h_0()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(unit(12.))
}

fn footer() -> Div {
    div()
        .flex_none()
        .w_full()
        .flex()
        .items_center()
        .justify_end()
        .gap(unit(8.))
}

fn diagnostic(message: &str, error: bool) -> Div {
    div()
        .flex_none()
        .blue_text(TextRole::Callout)
        .text_color(rgb(if error {
            palette::DANGER
        } else {
            palette::MUTED
        }))
        .child(message.to_owned())
}

struct Converter {
    host: ToolHost,
    dialog: Option<DialogId>,
    draft: ConverterDraft,
    error: Option<String>,
}

impl Converter {
    fn composing(&self, cx: &App) -> bool {
        self.draft.input.read(cx).is_composing() || self.draft.output.read(cx).is_composing()
    }

    fn convert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.host.owns(window, cx) || self.composing(cx) {
            return;
        }
        self.error = match conversion::convert(&self.draft.input.read(cx).value()) {
            Ok(result) => {
                self.draft
                    .output
                    .update(cx, |editor, cx| editor.replace_all(result, window, cx));
                None
            }
            Err(error) => Some(error),
        };
        cx.notify();
    }
}

impl Render for Converter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reserve the label, gap and two full code lines plus field padding
        // and borders. Share spare height equally when the form fits.
        let section_height =
            unit(TextRole::Callout.line_height() + 4. + 2. * (TextRole::Body.line_height() + 8.))
                .to_pixels(window.rem_size())
                + (InputSize::default().input_py() + px(1.)) * 2.;
        let section = |label, editor| {
            div()
                .flex_1()
                .min_h(section_height)
                .flex()
                .flex_col()
                .gap(unit(4.))
                .child(
                    div()
                        .flex_none()
                        .blue_text(TextRole::Callout)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(rgb(palette::MUTED))
                        .child(label),
                )
                .child(field(label, editor, false))
        };
        let form = body()
            .gap(unit(8.))
            .child(section("f-Statements (Input)", &self.draft.input))
            .child(
                footer().child(
                    button("convert-ftgen", "Convert to FTGEN", false, cx)
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(|view, _, window, cx| view.convert(window, cx))),
                ),
            )
            .when_some(self.error.as_deref(), |body, error| {
                body.child(diagnostic(error, true).debug_selector(|| "ftable-error".into()))
            })
            .child(section("ftgen Statements (Output)", &self.draft.output))
            .child(
                footer().child(button("close-converter", "Close", false, cx).on_click(
                    cx.listener(|view, _, window, cx| {
                        if !view.composing(cx)
                            && view.host.owns(window, cx)
                            && let Some(id) = view.dialog.take()
                        {
                            window.close_dialog_by_id(id, cx);
                        }
                    }),
                )),
            )
            .overflow_y_scrollbar()
            .id("ftable-form");

        div()
            .debug_selector(|| "ftable-converter".into())
            .size_full()
            .min_h_0()
            .child(form)
    }
}

enum OptionsState {
    Loading,
    Unreadable(String),
    Ready {
        file: Arc<OptionsFile>,
        save_error: Option<String>,
    },
    Saving,
}

struct Options {
    host: ToolHost,
    dialog: Option<DialogId>,
    editor: Entity<EditorState>,
    state: OptionsState,
    path: Option<PathBuf>,
}

impl Options {
    fn can_dismiss(&self, cx: &App) -> bool {
        !matches!(self.state, OptionsState::Saving) && !self.editor.read(cx).is_composing()
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let task = cx.background_spawn(async move { OptionsFile::open(path) });
        cx.spawn_in(window, async move |view, cx| {
            let loaded = task.await;
            _ = cx.update(|window, cx| {
                _ = view.update(cx, |view, cx| {
                    if !view.host.owns(window, cx) {
                        return;
                    }
                    view.state = match loaded {
                        Ok(file) => {
                            view.editor.update(cx, |editor, cx| {
                                editor.set_value(file.text().to_owned(), window, cx);
                            });
                            OptionsState::Ready {
                                file: Arc::new(file),
                                save_error: None,
                            }
                        }
                        Err(error) => OptionsState::Unreadable(format!("Read failed. {error}")),
                    };
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let OptionsState::Ready { file, .. } = &self.state else {
            return;
        };
        let Some(id) = self.dialog else {
            return;
        };
        let editor = self.editor.read(cx);
        if !self.host.owns(window, cx) || editor.is_composing() {
            return;
        }
        let draft = editor.value().to_string();
        let file = file.clone();
        self.state = OptionsState::Saving;
        cx.notify();
        let task = cx.background_spawn(async move {
            let result = file.save(&draft);
            (file, result)
        });
        cx.spawn_in(window, async move |view, cx| {
            let (file, result) = task.await;
            _ = cx.update(|window, cx| {
                _ = view.update(cx, |view, cx| {
                    if !view.host.owns(window, cx) {
                        window.close_dialog_by_id(id, cx);
                        return;
                    }
                    match result {
                        Ok(()) => {
                            view.dialog = None;
                            window.close_dialog_by_id(id, cx);
                        }
                        Err(error) => {
                            view.state = OptionsState::Ready {
                                file,
                                save_error: Some(format!("Save failed. {error}")),
                            };
                            cx.notify();
                        }
                    }
                });
            });
        })
        .detach();
    }
}

impl Render for Options {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.state {
            OptionsState::Loading => Some(("Loading…", false)),
            OptionsState::Saving => Some(("Saving…", false)),
            OptionsState::Unreadable(error)
            | OptionsState::Ready {
                save_error: Some(error),
                ..
            } => Some((error.as_str(), true)),
            OptionsState::Ready {
                save_error: None, ..
            } => None,
        };
        let ready = matches!(self.state, OptionsState::Ready { .. });
        body()
            .debug_selector(|| "csound-options-editor".into())
            .child(field(
                ".csound7rc configuration content",
                &self.editor,
                !ready,
            ))
            .when_some(status, |body, (message, error)| {
                body.child(diagnostic(message, error))
            })
            .child(
                footer()
                    .when_some(self.path.as_deref(), |footer, path| {
                        footer.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .blue_text(TextRole::Callout)
                                .text_color(rgb(palette::MUTED))
                                .child(path.display().to_string()),
                        )
                    })
                    .child(
                        button("cancel-csound-options", "Cancel", false, cx)
                            .disabled(matches!(self.state, OptionsState::Saving))
                            .on_click(cx.listener(|view, _, window, cx| {
                                if view.can_dismiss(cx)
                                    && view.host.owns(window, cx)
                                    && let Some(id) = view.dialog.take()
                                {
                                    window.close_dialog_by_id(id, cx);
                                }
                            })),
                    )
                    .child(
                        button("save-csound-options", "Save", true, cx)
                            .disabled(!ready)
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                            .on_click(cx.listener(|view, _, window, cx| view.save(window, cx))),
                    ),
            )
    }
}
