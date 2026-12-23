//! Test Opcode formats a local read-only declaration in the panel's current host.
use super::{OpcodePanel, view::EDITOR_FILL};
use crate::{
    csound,
    style::{palette, unit},
};
use blue_data::project::{ProjectOpcodeSnapshot, ProjectOpcodeStyle};
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName, WindowExt,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::{DialogClose, DialogEntrance, DialogId},
        input::{Editor, EditorState, GutterStyle, TabSize},
    },
    *,
};
use std::{cell::Cell, rc::Rc};

const TITLE: &str = "User-Defined Opcode";

pub(super) struct Preview {
    host: AnyWindowHandle,
    root: EntityId,
    dialog: DialogId,
    visible: Rc<Cell<bool>>,
    #[cfg(test)]
    editor: WeakEntity<EditorState>,
}

impl Preview {
    fn owns_window(&self, window: &Window, cx: &App) -> bool {
        window.window_handle() == self.host
            && crate::window_content_id(window, cx) == Some(self.root)
    }
}

impl OpcodePanel {
    pub(in crate::workbench) fn preview_visible(&self) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|preview| preview.visible.get())
    }

    pub(super) fn preview_button(&self, cx: &Context<Self>) -> Button {
        Button::new("opcode-test")
            .debug_selector(|| "opcode-test".into())
            // Kit blends a custom button's idle color with transparency.
            // Use the opaque Electron accent while keeping hover and press.
            .bg(rgb(palette::PRIMARY))
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(rgb(palette::PRIMARY).into())
                    .foreground(rgb(palette::ON_PRIMARY).into())
                    .hover(rgb(palette::PRIMARY_HOVER).into())
                    .active(rgb(palette::PRIMARY_HOVER).into()),
            )
            .flex_none()
            .self_end()
            .h(unit(24.))
            .px(unit(12.))
            .py_0()
            .text_size(unit(13.))
            .font_weight(FontWeight::MEDIUM)
            .accessibility_label("Test Opcode")
            .disabled(!self.accepts_editor_commands(cx) || self.composing(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(4.))
                    .child(Icon::new(IconName::Play).size(unit(12.)))
                    .child("Test Opcode"),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|panel, _, window, cx| {
                panel.open_preview(window, cx);
            }))
    }

    #[cfg(test)]
    pub(in crate::workbench) fn preview_editor(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<Entity<EditorState>> {
        let preview = self.preview.as_ref()?;
        if preview.visible.get() && preview.owns_window(window, cx) {
            preview.editor.upgrade()
        } else {
            None
        }
    }

    pub(in crate::workbench) fn open_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = self.command_scope(window, cx) else {
            return false;
        };
        let Some(selected) = self.selected() else {
            return false;
        };
        // An effect editor already occupies a modal. Kit stacks the preview
        // above it and restores focus to the invoking dialog on dismissal.
        if !self.is_effect() && window.has_active_dialog(cx) {
            return false;
        }
        let Some([name, out_types, inputs, code, _]) = from.values else {
            return false;
        };
        let Ok(style) = ProjectOpcodeStyle::try_from(selected.style.to_owned()) else {
            return false;
        };
        let source = ProjectOpcodeSnapshot::format_source(
            &name.to_string(),
            style,
            &out_types.to_string(),
            &inputs.to_string(),
            &code.to_string(),
        );
        self.dismiss_preview(window, cx);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: true,
                })
                .default_value(source)
        });
        #[cfg(test)]
        let probe = editor.downgrade();
        let root = from.root;
        let visible = Rc::new(Cell::new(true));
        let closed = visible.clone();
        self.deactivate(cx);
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let viewport = window.viewport_size();
            let editor = editor.clone();
            let closed = closed.clone();
            dialog
                .title(TITLE)
                .centered()
                .entrance(DialogEntrance::None)
                .w(viewport.width * 0.8)
                .h(crate::window_frame::dialog_height(
                    viewport.height * 0.8,
                    px(0.),
                    window,
                ))
                .min_h_0()
                .px(unit(16.))
                .pt(unit(14.))
                .pb_0()
                .gap_0()
                .rounded(unit(8.))
                .bg(rgb(EDITOR_FILL))
                .border_color(rgba(palette::MENU_BORDER))
                .text_color(rgb(palette::EMPHASIS))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, _| closed.set(false))
                .content(move |content, _, _| {
                    content.min_h_0().px_0().child(
                        div()
                            .debug_selector(|| "opcode-preview".into())
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .debug_selector(|| "opcode-preview-code".into())
                                    .flex_1()
                                    .min_h_0()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .rounded(unit(8.))
                                    .border_1()
                                    .border_color(rgb(palette::SURFACE_EDGE))
                                    .py(unit(8.))
                                    .child(
                                        Editor::new(&editor)
                                            .aria_label("Generated UDO source")
                                            .readonly(true)
                                            .appearance(false)
                                            .bordered(false)
                                            .h(relative(1.))
                                            .text_size(unit(13.))
                                            .line_height(unit(18.))
                                            .gutter_style(
                                                GutterStyle::default().with_gap(unit(16.)),
                                            )
                                            .bg(rgb(EDITOR_FILL)),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(unit(-34.))
                                    .right(unit(16.))
                                    .size(unit(24.))
                                    .child(DialogClose::new().trigger(|button| {
                                        button
                                            .debug_selector(|| "opcode-preview-close".into())
                                            .ghost()
                                            .size(unit(24.))
                                            .text_color(rgb(palette::MUTED))
                                            .icon(IconName::Close)
                                    })),
                            ),
                    )
                })
        });
        self.preview = Some(Preview {
            host: window.window_handle(),
            root,
            dialog,
            visible,
            #[cfg(test)]
            editor: probe,
        });
        true
    }

    pub(in crate::workbench) fn dismiss_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preview) = self.preview.take() else {
            return;
        };
        if !preview.visible.replace(false) {
            return;
        }
        let close = |window: &mut Window, cx: &mut App| {
            if preview.owns_window(window, cx) {
                window.close_dialog_by_id(preview.dialog, cx);
            }
        };
        if preview.host == window.window_handle() {
            close(window, cx);
        } else {
            let _ = preview.host.update(cx, |_, window, cx| close(window, cx));
        }
    }
}
