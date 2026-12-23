use super::{OpcodeField, OpcodeOwner, OpcodePanel, OpcodeTab, transfer::Transfer};
use crate::style::{palette, unit};
use crate::workbench::code_repository;
use crate::workbench::file_manager::FileDrag;
use blue_data::project::ProjectOpcodeSnapshot;
use gpui_kit::{
    base::{Tab, Tabs},
    component::{
        ActiveTheme,
        input::{Copy, Cut, Editor, EditorState, GutterStyle, Paste, Textarea, TextareaState},
    },
    prelude::FluentBuilder,
    *,
};

const TABLE_FILL: u32 = 0x000000;
pub(super) const INPUT_FILL: u32 = 0x0a0f1a;
pub(super) const EDITOR_FILL: u32 = 0x0d1524;
const STYLE_BADGE: u32 = 0x111a2d;
const LABEL_TEXT: u32 = 0x8a99b5;
const COLUMNS: [f32; 4] = [0.226, 0.212, 0.204, 0.358];
const COLUMN_LABELS: [&str; 4] = ["Name", "Style", "Out Types", "In Types / Input Args"];

fn udo_file_style(style: StyleRefinement, dragged: &[std::path::PathBuf]) -> StyleRefinement {
    if crate::workbench::file_drop::offers(dragged, super::files::DROPPED_UDO_FILES) {
        style.border_b_2().border_color(rgb(palette::PRIMARY))
    } else {
        style
    }
}

impl Focusable for OpcodePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.table_focus.clone()
    }
}

impl Render for OpcodePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = match self.owner {
            OpcodeOwner::Project => "project-opcodes",
            OpcodeOwner::Instrument(_) => "instrument-opcodes",
            OpcodeOwner::Machine { .. } => "machine-opcodes",
            OpcodeOwner::Effect { .. } => "effect-opcodes",
        };
        self.split
            .layout(
                id,
                self.state.as_ref().is_some_and(|s| s.opcodes.len() > 1),
                self.table(cx),
                self.definition(window, cx),
                window,
                cx,
            )
            .bg(rgb(INPUT_FILL))
            .text_size(unit(13.))
            .line_height(unit(16.))
            .text_color(rgb(palette::FOREGROUND))
    }
}

impl OpcodePanel {
    fn table(&self, cx: &Context<Self>) -> Div {
        let (label, empty) = match self.owner {
            OpcodeOwner::Project => ("Project UDOs", "This project has no UDOs."),
            OpcodeOwner::Instrument(_) => ("Instrument UDOs", "This instrument has no UDOs."),
            OpcodeOwner::Machine { .. } => ("Machine UDOs", "This Machine has no private UDOs."),
            OpcodeOwner::Effect { .. } => ("Effect UDOs", "This effect has no UDOs."),
        };
        let rows = self
            .state
            .as_ref()
            .map_or(&[][..], |s| s.opcodes.as_slice());
        div()
            .debug_selector(|| "opcode-table".into())
            .flex()
            .flex_col()
            .w_full()
            .flex_none()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(TABLE_FILL))
            .child(self.toolbar(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(unit(33.))
                    .flex_none()
                    .bg(rgb(palette::SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette::BRIGHT))
                    .children(
                        COLUMN_LABELS
                            .into_iter()
                            .enumerate()
                            .map(|(index, label)| cell(index).child(div().truncate().child(label))),
                    ),
            )
            .child(
                crate::workbench::file_drop::on_files(
                    div()
                        .id("opcode-rows")
                        .debug_selector(|| "opcode-rows".into()),
                    cx,
                    Self::drop_udo_files,
                )
                .drag_over::<FileDrag>(|style, drag, _, _| {
                    udo_file_style(style, std::slice::from_ref(&drag.0.path))
                })
                .drag_over::<ExternalPaths>(|style, dropped, _, _| {
                    udo_file_style(style, dropped.paths())
                })
                .can_drop(|data, _, cx| {
                    // A dropped file is read and checked after its release.
                    crate::workbench::file_drop::paths(data).is_some()
                        || crate::workbench::library_transfer::drag_value(data, cx)
                            .is_some_and(|v| v.kind == blue_host::libraries::LibraryType::Udo)
                })
                .on_drop(cx.listener(Self::drop_udo))
                .on_drop(cx.listener(
                    |panel, drag: &crate::workbench::library_transfer::ProjectDrag, window, cx| {
                        if let Some(value) = drag.transfer() {
                            panel.drop_udo(&value, window, cx)
                        }
                    },
                ))
                .role(Role::Table)
                .aria_label(label)
                .track_focus(&self.table_focus)
                .tab_index(0)
                .focus_visible(|style| style.bg(rgb(palette::PANEL_HEADER)))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.table_scroll)
                .on_key_down(cx.listener(Self::select_relative))
                .on_action(cx.listener(|panel, _: &Copy, window, cx| {
                    panel.transfer_key(Transfer::Copy, window, cx)
                }))
                .on_action(cx.listener(|panel, _: &Cut, window, cx| {
                    panel.transfer_key(Transfer::Cut, window, cx)
                }))
                .on_action(cx.listener(|panel, _: &Paste, window, cx| {
                    panel.transfer_key(Transfer::Paste, window, cx)
                }))
                .children(
                    rows.iter()
                        .enumerate()
                        .map(|(index, row)| self.row(index, row, self.rows.contains(&row.id), cx)),
                )
                .when(rows.is_empty(), |table| {
                    table.child(
                        div()
                            .px(unit(12.))
                            .py(unit(8.))
                            .text_color(rgb(palette::MUTED))
                            .child(empty),
                    )
                }),
            )
    }

    fn row(
        &self,
        index: usize,
        row: &ProjectOpcodeSnapshot,
        selected: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = row.id.clone();
        let style = row.style;
        let edited_out_types = display_types(&row.out_types);
        let edited_inputs = display_types(&row.inputs);
        let target = id.clone();
        let context_id = id.clone();
        let row = div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || format!("opcode-row-{index}"))
            .on_drag(
                self.row_drag(id.clone(), row.name.clone(), cx),
                crate::workbench::library_transfer::ProjectDrag::start,
            )
            .role(Role::Row)
            .aria_label(format!(
                "{}, {style}, {edited_out_types}, {edited_inputs}",
                row.name
            ))
            .aria_selected(selected)
            .flex()
            .items_center()
            .h(unit(41.))
            .pt(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .cursor_pointer()
            .when_else(
                selected,
                |row| row.bg(rgba(palette::SELECTION)),
                |row| row.hover(|style| style.bg(rgb(palette::PRIMARY).opacity(0.1))),
            )
            .child(
                cell(0).child(
                    div()
                        .text_color(rgb(palette::BRIGHT))
                        .truncate()
                        .child(row.name.clone()),
                ),
            )
            .child(
                cell(1).child(
                    div()
                        .max_w_full()
                        .truncate()
                        .rounded(unit(4.))
                        .px(unit(6.))
                        .py(unit(2.))
                        .text_size(unit(12.))
                        .line_height(unit(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .when_else(
                            style == "CLASSIC",
                            |badge| {
                                badge
                                    .bg(rgba(palette::SELECTION))
                                    .text_color(rgb(palette::PRIMARY))
                            },
                            |badge| badge.bg(rgb(STYLE_BADGE)).text_color(rgb(palette::BRIGHT)),
                        )
                        .child(style),
                ),
            )
            .child(cell(2).child(div().truncate().child(edited_out_types.to_owned())))
            .child(cell(3).child(div().truncate().child(edited_inputs.to_owned())))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |panel, _, window, cx| {
                    // Opening a menu must not apply or discard an unfinished edit.
                    if panel.accepts_editor_commands(cx)
                        && !panel.dirty(cx)
                        && panel.project.read(cx).can_set_range(cx)
                        && !panel.rows.contains(&context_id)
                    {
                        panel.select(&context_id, window, cx);
                    }
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                // The current buffer keeps focus until its owner accepts a switch.
                window.prevent_default();
            })
            .on_click(cx.listener(move |panel, event: &ClickEvent, window, cx| {
                let modifiers = event.modifiers();
                let toggle = modifiers.secondary(cx);
                if !modifiers.shift
                    && !toggle
                    && panel.selected_key() == Some(id.as_str())
                    && !panel.composing(cx)
                {
                    window.focus(&panel.table_focus, cx);
                } else {
                    panel.request_row_selection(&id, toggle, modifiers.shift, window, cx);
                }
            }));
        self.row_menu(row, target, cx)
    }

    fn select_relative(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.secondary(cx) && !modifiers.shift && !modifiers.alt {
            let command = match event.keystroke.key.as_str() {
                "c" => Transfer::Copy,
                "x" => Transfer::Cut,
                "v" => Transfer::Paste,
                _ => return,
            };
            self.transfer_key(command, window, cx);
            return;
        }
        if modifiers != Modifiers::default() {
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let rows = &state.opcodes;
        let selected = self
            .selected_key()
            .and_then(|id| rows.iter().position(|row| row.id == id));
        let next = match event.keystroke.key.as_str() {
            "up" => selected.map_or(0, |index| index.saturating_sub(1)),
            "down" => selected.map_or(0, |index| (index + 1).min(rows.len().saturating_sub(1))),
            "home" => 0,
            "end" => rows.len().saturating_sub(1),
            _ => return,
        };
        if let Some(row) = rows.get(next) {
            let id = row.id.clone();
            cx.stop_propagation();
            self.request_select(&id, window, cx);
        }
    }

    fn definition(&self, window: &Window, cx: &Context<Self>) -> Div {
        let content = div().flex().flex_col().flex_1().min_h_0().min_w_0();
        let Some((selected, editor)) = self.selected().zip(self.editor()) else {
            return content
                .justify_center()
                .items_center()
                .px(unit(12.))
                .text_color(rgb(palette::MUTED))
                .child("Select a single UDO to edit its properties.");
        };
        let modern = selected.style == "MODERN";
        let [Some(name), Some(out_types), Some(inputs)] = [
            OpcodeField::Name,
            OpcodeField::OutTypes,
            OpcodeField::Inputs,
        ]
        .map(|field| self.signature_input(field)) else {
            return content;
        };
        let code = self.tab == OpcodeTab::Code;
        let selector = if code {
            "opcode-code-editor"
        } else {
            "opcode-comments-editor"
        };
        let editor_label = if code {
            "UDO code editor"
        } else {
            "UDO comments editor"
        };
        content
            .when(self.retaining_draft(cx), |content| {
                content.child(
                    div()
                        .flex_none()
                        .px(unit(12.))
                        .py(unit(8.))
                        .text_color(rgb(palette::WARNING))
                        .child(
                            "These edits belong to the previous instrument. Copy your text or press Escape in the editor to discard it.",
                        ),
                )
            })
            .child(
                div()
                    .debug_selector(|| "opcode-signature".into())
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(unit(12.))
                    .px(unit(12.))
                    .py(unit(8.))
                    .bg(rgb(palette::SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        div()
                            .flex()
                            .gap(unit(12.))
                            .child(
                                editable_field("Opcode Name", "opcode-name", &name, window, cx)
                                    .flex_1(),
                            )
                            .child(
                                field_label("Style")
                                    .w(unit(128.))
                                    .max_w(relative(0.36))
                                    .child(self.style_control(selected.style, cx)),
                            )
                            .child(self.preview_button(cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(unit(12.))
                            .child(
                                editable_field(
                                    "Out Types",
                                    "opcode-out-types",
                                    &out_types,
                                    window,
                                    cx,
                                )
                                .flex_1(),
                            )
                            .child(
                                editable_field(
                                    if modern {
                                        "Input Arguments"
                                    } else {
                                        "In Types"
                                    },
                                    "opcode-inputs",
                                    &inputs,
                                    window,
                                    cx,
                                )
                                .flex_1(),
                            ),
                    ),
            )
            .child(self.tabs(cx))
            .child(
                div()
                    .debug_selector(move || selector.into())
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .rounded(unit(8.))
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(EDITOR_FILL))
                    .py(unit(8.))
                    .when(code, |frame| {
                        let source = editor.clone();
                        let panel = cx.weak_entity();
                        frame.on_action(
                            move |action: &code_repository::InsertSnippet, window, cx| {
                                Self::choose_snippet(&panel, action, &source, window, cx);
                            },
                        )
                    })
                    .child(
                        Editor::new(&editor)
                            .aria_label(editor_label)
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.))
                            .text_size(unit(13.))
                            .line_height(unit(18.))
                            .bg(rgb(EDITOR_FILL))
                            .when_else(
                                code,
                                |input| {
                                    code_repository::offer(input, &editor).gutter_style(
                                        GutterStyle::default().with_gap(unit(16.)),
                                    )
                                },
                                |editor| editor.font_family(cx.theme().font_family.clone()),
                            ),
                    ),
            )
    }

    fn choose_snippet(
        panel: &WeakEntity<Self>,
        action: &code_repository::InsertSnippet,
        source: &Entity<EditorState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(revision) = panel.upgrade().map(|panel| panel.read(cx).revision(cx)) else {
            return;
        };
        let panel = panel.clone();
        let id = source.entity_id();
        code_repository::choose(
            action,
            source,
            move |window, cx| {
                let Some(panel) = panel.upgrade() else {
                    return false;
                };
                let panel = panel.read(cx);
                !panel.project.read(cx).prompt_active()
                    && panel.tab == OpcodeTab::Code
                    && panel
                        .buffers
                        .as_ref()
                        .is_some_and(|buffers| buffers.code.entity_id() == id)
                    && panel.revision(cx) == revision
                    && panel.accepts_editor_commands(cx)
                    && panel.owns_window(window, cx)
            },
            window,
            cx,
        );
    }

    fn tabs(&self, cx: &Context<Self>) -> Tabs {
        Tabs::new("opcode-tabs")
            .flex()
            .flex_none()
            .h(unit(35.))
            .px(unit(8.))
            .bg(rgb(palette::SIDEBAR))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(
                [
                    ("opcode-code-tab", "Code", OpcodeTab::Code),
                    ("opcode-comments-tab", "Comments", OpcodeTab::Comments),
                ]
                .map(|(selector, label, tab)| {
                    let active = tab == self.tab;
                    Tab::new(selector)
                        .debug_selector(move || selector.into())
                        .accessibility_label(label)
                        .selected(active)
                        .relative()
                        .flex_none()
                        .h(unit(34.))
                        .px(unit(12.))
                        .pb(unit(2.))
                        .text_color(rgb(if active {
                            palette::BRIGHT
                        } else {
                            palette::MUTED
                        }))
                        .cursor_pointer()
                        .hover(|style| style.text_color(rgb(palette::BRIGHT)))
                        .focus_visible(|style| style.bg(rgb(palette::BUTTON)))
                        .child(div().child(label))
                        .when(active, |tab| {
                            tab.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .bottom_0()
                                    .h(unit(2.))
                                    .bg(rgb(palette::PRIMARY)),
                            )
                        })
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(move |panel, _, window, cx| {
                            panel.set_tab(tab, window, cx);
                        }))
                }),
            )
    }
}

fn display_types(types: &str) -> &str {
    if types.is_empty() { "-" } else { types }
}

fn cell(index: usize) -> Div {
    div()
        .flex()
        .items_center()
        .w(relative(COLUMNS[index]))
        .min_w_0()
        .flex_none()
        .px(unit(12.))
}

fn field_label(label: &'static str) -> Div {
    div().flex().flex_col().min_w_0().gap(unit(4.)).child(
        div()
            .truncate()
            .text_color(rgb(LABEL_TEXT))
            .child(label.to_uppercase()),
    )
}

fn field_chrome(focused: bool) -> Div {
    div()
        .h(unit(26.))
        .flex()
        .items_center()
        .min_w_0()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(if focused {
            palette::PRIMARY
        } else {
            palette::SURFACE_EDGE
        }))
        .bg(rgb(INPUT_FILL))
        .text_color(rgb(palette::BRIGHT))
}

fn editable_field(
    label: &'static str,
    selector: &'static str,
    input: &Entity<TextareaState>,
    window: &Window,
    cx: &App,
) -> Div {
    field_label(label).child(
        field_chrome(input.focus_handle(cx).is_focused(window))
            .debug_selector(move || selector.into())
            .overflow_hidden()
            .child(
                Textarea::new(input)
                    .h(relative(1.))
                    .w_full()
                    .appearance(false)
                    .bordered(false)
                    .aria_label(label),
            ),
    )
}
