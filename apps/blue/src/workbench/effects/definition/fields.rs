//! The dialog fields own transient input buffers. Only the dialog owner can
//! turn an accepted definition and the staged widget changes into a command.
use super::Draft;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::workbench::code_repository;
use crate::{
    csound,
    style::{palette, unit},
    workbench::{bsb::BsbSurface, opcodes::OpcodePanel},
};
use blue_data::project::{EffectEdit, EffectSnapshot};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    component::{
        ActiveTheme, Icon, IconName,
        button::{Button, ButtonVariants},
        input::{Editor, EditorState, GutterStyle, InputEvent, TabSize, Textarea, TextareaState},
        menu::{DropdownMenu, PopupMenuItem},
    },
    *,
};
use std::rc::Rc;

const INPUT_FILL: u32 = 0x0a0f1a;
const EDITOR_FILL: u32 = 0x0d1524;
const MAX_PORTS: i64 = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Interface,
    Code,
    Udo,
    Comments,
}

pub(super) enum Action {
    Accept,
    Cancel,
    StageOpcode,
    LeftOpcode,
}

pub(super) struct Fields {
    tab: Tab,
    title: &'static str,
    surface: Entity<BsbSurface>,
    name: Entity<TextareaState>,
    inputs: Entity<TextareaState>,
    outputs: Entity<TextareaState>,
    initial: [SharedString; 5],
    initial_modern: bool,
    original_ports: [i64; 2],
    modern: bool,
    xin: SharedString,
    xout: SharedString,
    code: Entity<EditorState>,
    opcodes: Entity<OpcodePanel>,
    comments: Entity<EditorState>,
    error: Option<String>,
    field_error: Option<EntityId>,
    ok_focus: FocusHandle,
    cancel_focus: FocusHandle,
    _input_events: [Subscription; 5],
    _header_keys: Subscription,
}

impl EventEmitter<Action> for Fields {}

impl Fields {
    pub(super) fn new(
        initial: EffectSnapshot,
        draft: WeakEntity<Draft>,
        surface: Entity<BsbSurface>,
        opcodes: Entity<OpcodePanel>,
        title: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = header_buffer(initial.name, window, cx);
        let inputs = header_buffer(initial.inputs.to_string(), window, cx);
        let outputs = header_buffer(initial.outputs.to_string(), window, cx);
        let code = editor_buffer(initial.code, true, window, cx);
        let completion_fields = cx.weak_entity();
        let code_ref = code.downgrade();
        code.update(cx, |code, _| {
            csound::completion::install(code, code_ref, move |window, cx| {
                let fields = completion_fields.upgrade()?;
                let fields = fields.read(cx);
                let draft = draft.upgrade()?;
                let draft = draft.read(cx);
                if fields.tab != Tab::Code || !draft.current(window, cx) {
                    return None;
                }
                let definitions = fields
                    .opcodes
                    .read(cx)
                    .effect_completion_scope(window, cx)?;
                let widget_keys = draft
                    .document()
                    .effect_replacement_keys(draft.target())
                    .unwrap_or_default();
                Some(csound::completion::Scope {
                    definitions,
                    widget_keys,
                })
            });
        });
        let comments = editor_buffer(initial.comments, false, window, cx);
        let input_events = [
            cx.subscribe(&name, |this, _, event: &InputEvent, cx| {
                this.text_changed(event, cx);
            }),
            cx.subscribe(&inputs, |this, _, event: &InputEvent, cx| {
                this.ports_changed(event, cx);
            }),
            cx.subscribe(&outputs, |this, _, event: &InputEvent, cx| {
                this.ports_changed(event, cx);
            }),
            cx.subscribe(&code, |this, _, event: &InputEvent, cx| {
                this.text_changed(event, cx);
            }),
            cx.subscribe(&comments, |this, _, event: &InputEvent, cx| {
                this.text_changed(event, cx);
            }),
        ];
        let view = cx.weak_entity();
        let host = window.window_handle();
        cx.observe(&surface, |this, surface, cx| {
            if this.field_error.is_some() && this.field_error != surface.read(cx).field_id() {
                this.field_error = None;
                if this.error.take().is_some() {
                    cx.notify();
                }
            }
        })
        .detach();
        let header_keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let modifiers = event.keystroke.modifiers;
            if window.window_handle() != host
                || modifiers
                    != (Modifiers {
                        shift: modifiers.shift,
                        ..Default::default()
                    })
                || !matches!(key, "tab" | "enter")
            {
                return;
            }
            let Some(fields) = view.upgrade() else {
                return;
            };
            if fields.read(cx).opcodes.read(cx).preview_visible() {
                return;
            }
            if key == "enter" && !modifiers.shift {
                let state = fields.read(cx);
                let action = if state.cancel_focus.is_focused(window) {
                    Action::Cancel
                } else if state.ok_focus.is_focused(window) {
                    Action::Accept
                } else {
                    return;
                };
                cx.stop_propagation();
                fields.update(cx, |_, cx| cx.emit(action));
                return;
            }
            // Header textareas navigate directly via Window, which can move
            // past the dialog focus trap. Wrap both ends explicitly.
            let fields = fields.read(cx);
            if key == "tab" && !modifiers.shift && fields.ok_focus.is_focused(window) {
                let focus = fields.name.focus_handle(cx);
                cx.stop_propagation();
                window.focus(&focus, cx);
                return;
            }
            let Some(input) = fields.focused_header(window, cx) else {
                return;
            };
            let composing = input.read(cx).is_composing();
            let wrap = (input == &fields.name && modifiers.shift).then(|| fields.ok_focus.clone());
            cx.stop_propagation();
            if key == "tab" && !composing {
                if let Some(last) = wrap {
                    window.focus(&last, cx);
                } else if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
        });
        Self {
            initial: [
                name.read(cx).value(),
                inputs.read(cx).value(),
                outputs.read(cx).value(),
                code.read(cx).value(),
                comments.read(cx).value(),
            ],
            initial_modern: initial.modern,
            tab: Tab::Interface,
            title,
            surface,
            name,
            inputs,
            outputs,
            original_ports: [initial.inputs, initial.outputs],
            modern: initial.modern,
            xin: input_label(initial.inputs, initial.modern).into(),
            xout: output_label(initial.outputs).into(),
            code,
            opcodes,
            comments,
            error: None,
            field_error: None,
            ok_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            cancel_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            _input_events: input_events,
            _header_keys: header_keys,
        }
    }

    pub(super) fn changed(&self, cx: &App) -> bool {
        self.modern != self.initial_modern
            || self.initial
                != [
                    self.name.read(cx).value(),
                    self.inputs.read(cx).value(),
                    self.outputs.read(cx).value(),
                    self.code.read(cx).value(),
                    self.comments.read(cx).value(),
                ]
    }

    pub(super) fn definition(&self, cx: &App) -> Result<EffectEdit, String> {
        if self.is_composing(cx) {
            return Err("Finish entering text before accepting the effect definition.".into());
        }
        let inputs = port(
            self.inputs.read(cx).value().as_str(),
            self.original_ports[0],
        )
        .ok_or("Input channels must be a whole number from 0 to 256.")?;
        let outputs = port(
            self.outputs.read(cx).value().as_str(),
            self.original_ports[1],
        )
        .ok_or("Output channels must be a whole number from 0 to 256.")?;
        Ok(EffectEdit::Definition {
            name: self.name.read(cx).value().to_string(),
            inputs,
            outputs,
            modern: self.modern,
            code: self.code.read(cx).value().to_string(),
            comments: self.comments.read(cx).value().to_string(),
        })
    }

    pub(super) fn in_interface(&self) -> bool {
        self.tab == Tab::Interface
    }

    pub(super) fn in_udo(&self) -> bool {
        self.tab == Tab::Udo
    }

    pub(super) fn reveal_udo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_tab(Tab::Udo, window, cx);
    }

    fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab || self.is_composing(cx) {
            return;
        }
        if self.in_udo() && self.opcodes.read(cx).dirty(cx) {
            cx.emit(Action::LeftOpcode);
        }
        if self.tab == Tab::Code {
            self.code
                .update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
        }
        self.tab = tab;
        self.opcodes.update(cx, |panel, cx| {
            panel.set_effect_tab(tab == Tab::Udo, window, cx);
        });
        cx.notify();
    }

    pub(super) fn is_composing(&self, cx: &App) -> bool {
        [&self.name, &self.inputs, &self.outputs]
            .iter()
            .any(|input| input.read(cx).is_composing())
            || [&self.code, &self.comments]
                .iter()
                .any(|input| input.read(cx).is_composing())
            || self.opcodes.read(cx).composing(cx)
    }

    pub(super) fn changed_code(&self, original: &str, cx: &App) -> Option<String> {
        let editor = self.code.read(cx);
        if editor.is_composing() {
            return None;
        }
        let code = editor.value();
        (code.as_str() != original).then(|| code.to_string())
    }

    #[cfg(test)]
    pub(super) fn code_for_test(&self) -> Entity<EditorState> {
        self.code.clone()
    }

    fn focused_header(&self, window: &Window, cx: &App) -> Option<&Entity<TextareaState>> {
        [&self.name, &self.inputs, &self.outputs]
            .into_iter()
            .find(|input| input.focus_handle(cx).is_focused(window))
    }

    pub(super) fn set_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.field_error = self.surface.read(cx).field_id();
        self.error = Some(message);
        cx.notify();
    }

    pub(super) fn clear_error(&mut self, cx: &mut Context<Self>) {
        self.field_error = None;
        if self.error.take().is_some() {
            cx.notify();
        }
    }

    fn protect_preedit(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            window.prevent_default();
        }
    }

    fn text_changed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) && self.error.take().is_some() {
            cx.notify();
        }
    }

    fn ports_changed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.error = None;
            self.refresh_labels(cx);
            cx.notify();
        }
    }

    fn refresh_labels(&mut self, cx: &App) {
        self.xin = port(
            self.inputs.read(cx).value().as_str(),
            self.original_ports[0],
        )
        .map(|n| input_label(n, self.modern).into())
        .unwrap_or_else(|| "Enter a valid input channel count to preview xin.".into());
        self.xout = port(
            self.outputs.read(cx).value().as_str(),
            self.original_ports[1],
        )
        .map(|n| output_label(n).into())
        .unwrap_or_else(|| "Enter a valid output channel count to preview xout.".into());
    }

    fn header(&self, window: &Window, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(unit(12.))
            .px(unit(12.))
            .py(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .child(
                header_input(&self.name, "effect-definition-name", "Effect name")
                    .flex_1()
                    .min_w(unit(80.)),
            )
            .child(
                field_label("In").child(
                    header_input(&self.inputs, "effect-definition-inputs", "Input channels")
                        .w(unit(56.)),
                ),
            )
            .child(
                field_label("Out").child(
                    header_input(
                        &self.outputs,
                        "effect-definition-outputs",
                        "Output channels",
                    )
                    .w(unit(56.)),
                ),
            )
            .child(field_label("Style").child(self.style_menu(window, cx)))
    }

    fn style_menu(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let current = self.modern;
        let weak = cx.weak_entity();
        let label = if current { "Modern" } else { "Classic" };
        div()
            .debug_selector(|| "effect-definition-style".into())
            .child(
                Button::new("effect-definition-style")
                    .ghost()
                    .compact()
                    .flex_none()
                    .h(unit(26.))
                    .px(unit(6.))
                    .py_0()
                    .rounded(unit(4.).to_pixels(window.rem_size()))
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(INPUT_FILL))
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label("Effect style")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(5.))
                            .blue_text(TextRole::Body)
                            .font_weight(FontWeight::NORMAL)
                            .child(label)
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(unit(14.))
                                    .text_color(rgb(palette::MUTED)),
                            ),
                    )
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        [
                            (false, "Classic", "effect-definition-classic"),
                            (true, "Modern", "effect-definition-modern"),
                        ]
                        .into_iter()
                        .fold(menu, |menu, (modern, label, id)| {
                            let weak = weak.clone();
                            menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    crate::style::popup::label(label)
                                        .debug_selector(move || id.into())
                                })
                                .accessibility_label(label)
                                .checked(current == modern)
                                .on_click(move |_, _, cx| {
                                    let _ = weak.update(cx, |this, cx| {
                                        this.modern = modern;
                                        this.error = None;
                                        this.refresh_labels(cx);
                                        cx.notify();
                                    });
                                }),
                            )
                        })
                    }),
            )
    }

    fn tabs(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .gap(unit(4.))
            .px(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .children(
                [
                    (
                        Tab::Interface,
                        "Interface",
                        "effect-definition-tab-interface",
                    ),
                    (Tab::Code, "Code", "effect-definition-tab-code"),
                    (Tab::Udo, "UDO", "effect-definition-tab-udo"),
                    (Tab::Comments, "Comments", "effect-definition-tab-comments"),
                ]
                .map(|(tab, label, id)| {
                    let selected = self.tab == tab;
                    div()
                        .debug_selector(move || id.into())
                        .flex_none()
                        .border_b(px(2.))
                        .border_color(if selected {
                            rgb(palette::PRIMARY).into()
                        } else {
                            transparent_black()
                        })
                        .child(
                            Button::new(id)
                                .ghost()
                                .compact()
                                .h(unit(32.))
                                .px(unit(12.))
                                .py_0()
                                .rounded_none()
                                .aria_selected(selected)
                                .text_color(rgb(if selected {
                                    palette::BRIGHT
                                } else {
                                    palette::MUTED
                                }))
                                .child(
                                    div()
                                        .blue_text(TextRole::Body)
                                        .font_weight(FontWeight::NORMAL)
                                        .child(label),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(Self::protect_preedit),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_tab(tab, window, cx);
                                })),
                        )
                }),
            )
    }

    fn choose_snippet(
        fields: &WeakEntity<Self>,
        action: &code_repository::InsertSnippet,
        code: &Entity<EditorState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let fields = fields.clone();
        code_repository::choose(
            action,
            code,
            move |_, cx| {
                fields
                    .upgrade()
                    .is_some_and(|fields| fields.read(cx).tab == Tab::Code)
            },
            window,
            cx,
        );
    }

    fn body(&self, cx: &Context<Self>) -> Div {
        let body = div().flex().flex_col().flex_1().min_h_0().overflow_hidden();
        match self.tab {
            Tab::Interface => body.child(self.surface.clone()),
            Tab::Code => body
                .child(
                    code_label("effect-definition-xin", self.xin.clone(), cx)
                        .italic()
                        .border_b_1(),
                )
                .child(
                    editor(
                        &self.code,
                        "effect-definition-code",
                        "Effect code editor",
                        true,
                    )
                    .on_action({
                        let fields = cx.weak_entity();
                        let code = self.code.clone();
                        move |action: &code_repository::InsertSnippet, window, cx| {
                            Self::choose_snippet(&fields, action, &code, window, cx);
                        }
                    }),
                )
                .child(
                    code_label("effect-definition-xout", self.xout.clone(), cx)
                        .font_weight(FontWeight::BOLD)
                        .border_t_1(),
                ),
            Tab::Udo => body
                .debug_selector(|| "effect-definition-udo".into())
                .child(self.opcodes.clone()),
            Tab::Comments => body.child(editor(
                &self.comments,
                "effect-definition-comments",
                "Effect comments editor",
                false,
            )),
        }
    }

    fn footer(&self, window: &Window, cx: &Context<Self>) -> Div {
        let radius = unit(8.).to_pixels(window.rem_size());
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(unit(8.))
            .px(unit(16.))
            .py(unit(12.))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .children(self.error.as_ref().map(|message| {
                div()
                    .debug_selector(|| "effect-definition-error".into())
                    .min_w_0()
                    .flex_1()
                    .text_color(rgb(palette::DANGER))
                    .child(message.clone())
            }))
            .child(
                footer_button("effect-definition-cancel", "Cancel", radius)
                    .track_focus(&self.cancel_focus)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::protect_preedit))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Action::Cancel))),
            )
            .child(
                footer_button("effect-definition-ok", "OK", radius)
                    .track_focus(&self.ok_focus)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::protect_preedit))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Action::Accept))),
            )
    }
}

impl Render for Fields {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "effect-definition-fields".into())
            // A local Apply shortcut stages the UDO in this dialog. The
            // active input handles its own undo/redo before these boundaries.
            .on_action(cx.listener(|this, _: &crate::ApplyProject, _, cx| {
                if this.in_udo() {
                    cx.emit(Action::StageOpcode);
                }
                cx.stop_propagation();
            }))
            .on_action(|_: &crate::UndoProject, _, cx| cx.stop_propagation())
            .on_action(|_: &crate::RedoProject, _, cx| cx.stop_propagation())
            .on_action(|_: &crate::DiscardProject, _, cx| cx.stop_propagation())
            .on_action(|_: &crate::SaveProject, _, cx| cx.stop_propagation())
            .on_action(|_: &crate::SaveAsProject, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && event.keystroke.modifiers == Modifiers::default()
                    && !this.is_composing(cx)
                    && !this.opcodes.read(cx).keeps_escape(window, cx)
                    && !(this.tab == Tab::Code && this.code.read(cx).completion_menu_state().open)
                {
                    cx.stop_propagation();
                    cx.emit(Action::Cancel);
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(INPUT_FILL))
            .text_color(rgb(palette::BRIGHT))
            .blue_text(TextRole::Body)
            .child(
                crate::style::dialog_heading(self.title)
                    .flex_none()
                    .px(unit(16.))
                    .py(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SIDEBAR)),
            )
            .child(self.header(window, cx))
            .child(self.tabs(cx))
            .child(self.body(cx))
            .child(self.footer(window, cx))
    }
}

fn header_buffer(
    text: String,
    window: &mut Window,
    cx: &mut Context<Fields>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        // A one-row textarea preserves authored tabs and newlines; the single
        // line input normalizes them out during initialization and paste.
        let mut input = TextareaState::new(window, cx)
            .rows(1)
            .soft_wrap(false)
            .submit_on_enter(true)
            .default_value(text);
        input.set_scrollbar_renderer(Some(Rc::new(|_, _, _| div().into_any_element())));
        input
    })
}

fn editor_buffer(
    text: String,
    csound_mode: bool,
    window: &mut Window,
    cx: &mut Context<Fields>,
) -> Entity<EditorState> {
    cx.new(|cx| {
        let state = EditorState::new(window, cx)
            .line_number(true)
            .indent_guides(csound_mode)
            .soft_wrap(!csound_mode)
            .tab_size(TabSize {
                tab_size: 4,
                hard_tabs: false,
            })
            .default_value(text);
        if csound_mode {
            state.language(csound::LANGUAGE)
        } else {
            state
                .auto_close(false)
                .smart_indent(false)
                .placeholder("Add notes for this effect...")
        }
    })
}

fn port(value: &str, original: i64) -> Option<i64> {
    let parsed = value.trim().parse::<i64>().ok()?;
    (parsed >= 0 && (parsed == original || parsed <= MAX_PORTS)).then_some(parsed)
}

fn port_names(prefix: &str, ports: i64) -> String {
    let mut names = (1..=ports.min(MAX_PORTS))
        .map(|n| format!("{prefix}{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    if ports > MAX_PORTS {
        names.push_str(", …");
    }
    names
}

fn input_label(ports: i64, modern: bool) -> String {
    let names = port_names("ain", ports);
    match (modern, ports) {
        (true, 0) => "; inputs passed by reference:".into(),
        (true, _) => format!("; inputs passed by reference: {names}"),
        (false, 0) => "xin".into(),
        (false, _) => format!("{names} xin"),
    }
}

fn output_label(ports: i64) -> String {
    if ports == 0 {
        "xout".into()
    } else {
        format!("xout {}", port_names("aout", ports))
    }
}

fn field_label(label: &'static str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(4.))
        .text_color(rgb(palette::MUTED))
        .child(label)
}

fn header_input(input: &Entity<TextareaState>, id: &'static str, label: &'static str) -> Div {
    div()
        .debug_selector(move || id.into())
        .min_w_0()
        .h(unit(26.))
        .child(crate::style::compact_textarea(
            Textarea::new(input)
                .appearance(false)
                .rounded(unit(4.))
                .bg(rgb(INPUT_FILL))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .text_color(rgb(palette::BRIGHT))
                .aria_label(label),
            26.,
        ))
}

fn code_label(id: &'static str, text: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .px(unit(12.))
        .py(unit(4.))
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(INPUT_FILL))
        .text_color(rgb(palette::MUTED))
        .font_family(cx.theme().mono_font_family.clone())
        .blue_text(TextRole::Callout)
        .whitespace_nowrap()
        .overflow_x_scroll()
        .child(text)
}

fn editor(input: &Entity<EditorState>, id: &'static str, label: &'static str, csound: bool) -> Div {
    div()
        .debug_selector(move || id.into())
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .rounded(unit(8.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(EDITOR_FILL))
        .child(
            Editor::new(input)
                .aria_label(label)
                .appearance(false)
                .bordered(false)
                .h(relative(1.))
                .bg(rgb(EDITOR_FILL))
                .blue_text(TextRole::Body)
                .gutter_style(GutterStyle::default().with_gap(unit(12.)))
                .when(csound, |editor| code_repository::offer(editor, input)),
        )
}

fn footer_button(id: &'static str, label: &'static str, radius: Pixels) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .ghost()
        .compact()
        .flex_none()
        .h(unit(25.))
        .px(unit(10.))
        .py_0()
        .rounded(radius)
        .border_1()
        .border_color(rgb(palette::BORDER))
        .bg(rgb(palette::SURFACE_EDGE))
        .text_color(rgb(palette::BRIGHT))
        .blue_text(TextRole::Callout)
        .font_weight(FontWeight::MEDIUM)
        .blue_label_role(label, TextRole::Callout)
}
