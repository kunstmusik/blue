use super::*;
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::Input,
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
};

impl Tab {
    const ALL: [Self; 6] = [
        Self::Interface,
        Self::Score,
        Self::Instrument,
        Self::Automation,
        Self::Udo,
        Self::Comments,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Score => "Score",
            Self::Instrument => "Instrument",
            Self::Automation => "Automation",
            Self::Udo => "UDO",
            Self::Comments => "Comments",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Interface => "machine-tab-interface",
            Self::Score => "machine-tab-score",
            Self::Instrument => "machine-tab-instrument",
            Self::Automation => "machine-tab-automation",
            Self::Udo => "machine-tab-udo",
            Self::Comments => "machine-tab-comments",
        }
    }
}

pub(super) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .outline()
        .compact()
        .h(unit(22.))
        .px(unit(6.))
        .py_0()
        .label(label)
}

pub(super) fn toolbar() -> Div {
    div()
        .flex()
        .flex_wrap()
        .flex_none()
        .items_center()
        .gap(unit(6.))
        .px(unit(8.))
        .py(unit(4.))
        .bg(rgb(palette::PANEL_HEADER))
        .border_b_1()
        .border_color(rgb(palette::BORDER))
}

fn output_name(output: MachineOutput) -> &'static str {
    match output {
        MachineOutput::Audio => "Audio",
        MachineOutput::Score => "Score",
        MachineOutput::Both => "Both",
    }
}

fn score_name(mode: MachineScoreMode) -> &'static str {
    match mode {
        MachineScoreMode::CsoundScore => "Note text",
        MachineScoreMode::Script => "Script",
    }
}

fn language_name(language: MachineLanguage) -> &'static str {
    match language {
        MachineLanguage::Python => "Python",
        MachineLanguage::JavaScript => "JavaScript",
        MachineLanguage::Clojure => "Clojure",
        MachineLanguage::External => "External",
    }
}

fn configuration(sound: &blue_data::project::MachineSound) -> MachineEdit {
    MachineEdit::SetConfiguration {
        output: sound.output,
        score_mode: sound.score_mode,
        language: sound.language,
        edit_enabled: sound.edit_enabled,
    }
}

fn choices<T: Copy + Eq + 'static>(
    id: &'static str,
    selected: T,
    options: &'static [T],
    scope: Option<&Scope>,
    name: fn(T) -> &'static str,
    assign: fn(&mut MachineEdit, T),
    cx: &Context<SoundObjectEditor>,
) -> impl IntoElement + use<T> {
    let owner = cx.weak_entity();
    let scope = scope.cloned();
    button(id, name(selected))
        .debug_selector(move || id.into())
        .disabled(scope.is_none())
        .dropdown_menu(move |menu, _, _| {
            options.iter().copied().fold(menu, |menu, value| {
                let scope = scope.clone();
                let owner = owner.clone();
                menu.item(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .debug_selector(move || format!("{id}-{}", name(value)))
                            .child(name(value))
                    })
                    .accessibility_label(name(value))
                    .checked(value == selected)
                    .on_click(move |_, window, cx| {
                        if let Some(scope) = &scope {
                            _ = owner.update(cx, |editor, cx| {
                                if value != selected
                                    && editor.machine_scope_current(scope, window, cx)
                                    && !editor.machine_dirty(cx)
                                {
                                    let mut edit = configuration(&scope.binding.sound);
                                    assign(&mut edit, value);
                                    cx.emit(Request::Machine(scope.clone(), Action::Commit(edit)));
                                }
                            });
                        }
                    }),
                )
            })
        })
}

impl SoundObjectEditor {
    pub(in crate::workbench::sound_object_editor) fn render_machine(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.machine.as_ref().expect("Machine state");
        let sound = &state.binding.sound;
        let scope = track_scope(self, window, cx);
        let dirty = state.changed(cx);
        let editable = scope.is_some();
        let presentation = self.presentation;
        let mut bar = toolbar()
            .children(
                Tab::ALL
                    .into_iter()
                    .filter(|tab| tab.visible(sound.output))
                    .map(|tab| {
                        let id = tab.id();
                        let current = state.tab == tab;
                        let button = if current {
                            button(id, tab.title())
                        } else {
                            button(id, tab.title()).ghost()
                        };
                        let scope = scope.clone();
                        button
                            .debug_selector(move || id.into())
                            .disabled(tab == Tab::Udo || !editable || (dirty && tab != state.tab))
                            .when(tab == Tab::Udo, |button| {
                                button.tooltip("Machine UDO editing is unavailable")
                            })
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if let Some(scope) = &scope
                                    && editor.machine_scope_current(scope, window, cx)
                                    && !editor.machine_dirty(cx)
                                    && let Some(state) = &mut editor.machine
                                {
                                    state.tab = tab;
                                    editor.presentation += 1;
                                    editor.cancel_object_test(cx);
                                    cx.notify();
                                }
                            }))
                    }),
            )
            .child(div().flex_1());
        if dirty {
            let apply_scope = scope.clone();
            bar = bar
                .child(
                    button("machine-apply", "Apply")
                        .debug_selector(|| "machine-apply".into())
                        .disabled(!editable)
                        .on_click(cx.listener(move |editor, _, window, cx| {
                            if let Some(scope) = &apply_scope
                                && editor.machine_scope_current(scope, window, cx)
                            {
                                cx.emit(Request::Machine(scope.clone(), Action::Apply));
                            }
                        })),
                )
                .child(
                    button("machine-cancel", "Cancel")
                        .debug_selector(|| "machine-cancel".into())
                        .on_click(cx.listener(move |editor, _, window, cx| {
                            if editor.visible
                                && editor.host == window.window_handle()
                                && editor.presentation == presentation
                            {
                                editor.reset(window, cx, None);
                            }
                        })),
                );
        }
        bar = bar
            .child(self.test_button("machine-test", scope.clone().map(TestScope::Machine), cx))
            .child(choices(
                "machine-output",
                sound.output,
                &[
                    MachineOutput::Audio,
                    MachineOutput::Score,
                    MachineOutput::Both,
                ],
                scope.as_ref().filter(|_| !dirty),
                output_name,
                |edit, chosen| {
                    if let MachineEdit::SetConfiguration { output, .. } = edit {
                        *output = chosen;
                    }
                },
                cx,
            ));

        let body = match state.tab {
            Tab::Interface => interface(state, editable, cx),
            Tab::Score => self.machine_score(state, &scope, cx).into_any_element(),
            Tab::Instrument => self
                .machine_instrument(state, &scope, cx)
                .into_any_element(),
            Tab::Automation => self.machine_automation(state, &scope, cx),
            Tab::Udo => div().into_any_element(),
            Tab::Comments => self
                .machine_code(state, MachineTextField::Comment, editable)
                .into_any_element(),
        };
        div()
            .debug_selector(|| "machine-editor".into())
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .text_size(unit(12.))
            .on_key_down(
                cx.listener(move |editor, event: &KeyDownEvent, window, cx| {
                    if test_shortcut(&event.keystroke)
                        && let Some(scope) = &scope
                    {
                        cx.stop_propagation();
                        editor.test(&TestScope::Machine(scope.clone()), window, cx);
                    }
                }),
            )
            .child(bar)
            .child(body)
    }

    fn edit_code_control(
        &self,
        state: &State,
        scope: &Option<Scope>,
        cx: &Context<Self>,
    ) -> Checkbox {
        let scope = scope.clone();
        Checkbox::new("machine-edit-code")
            .debug_selector(|| "machine-edit-code".into())
            .label("Edit code")
            .checked(state.binding.sound.edit_enabled)
            .disabled(scope.is_none() || state.changed(cx))
            .on_click(cx.listener(move |editor, checked: &bool, window, cx| {
                if let Some(scope) = &scope
                    && editor.machine_scope_current(scope, window, cx)
                    && !editor.machine_dirty(cx)
                {
                    let mut edit = configuration(&scope.binding.sound);
                    if let MachineEdit::SetConfiguration { edit_enabled, .. } = &mut edit {
                        *edit_enabled = *checked;
                    }
                    cx.emit(Request::Machine(scope.clone(), Action::Commit(edit)));
                }
            }))
    }

    fn machine_score(&self, state: &State, scope: &Option<Scope>, cx: &Context<Self>) -> Div {
        let sound = &state.binding.sound;
        let dirty = state.changed(cx);
        let editable = scope.is_some() && sound.edit_enabled;
        let mut header = toolbar().child("Score source").child(choices(
            "machine-score-mode",
            sound.score_mode,
            &[MachineScoreMode::CsoundScore, MachineScoreMode::Script],
            scope.as_ref().filter(|_| !dirty),
            score_name,
            |edit, chosen| {
                if let MachineEdit::SetConfiguration { score_mode, .. } = edit {
                    *score_mode = chosen;
                }
            },
            cx,
        ));
        if sound.score_mode == MachineScoreMode::Script {
            header = header.child("Language").child(choices(
                "machine-language",
                sound.language,
                &[
                    MachineLanguage::Python,
                    MachineLanguage::JavaScript,
                    MachineLanguage::Clojure,
                    MachineLanguage::External,
                ],
                scope.as_ref().filter(|_| !dirty),
                language_name,
                |edit, chosen| {
                    if let MachineEdit::SetConfiguration { language, .. } = edit {
                        *language = chosen;
                    }
                },
                cx,
            ));
        }
        let field = if sound.score_mode == MachineScoreMode::Script {
            MachineTextField::Code
        } else {
            MachineTextField::NoteText
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header.child(self.edit_code_control(state, scope, cx)))
            .when(
                sound.score_mode == MachineScoreMode::Script
                    && sound.language == MachineLanguage::External,
                |body| {
                    body.child(
                        div()
                            .flex_none()
                            .h(unit(68.))
                            .flex()
                            .flex_col()
                            .child(toolbar().child("Command Line"))
                            .child(self.machine_code(
                                state,
                                MachineTextField::CommandLine,
                                editable,
                            )),
                    )
                },
            )
            .child(self.machine_code(state, field, editable))
    }

    fn machine_instrument(&self, state: &State, scope: &Option<Scope>, cx: &Context<Self>) -> Div {
        use MachineTextField::*;
        let field = state.instrument_field;
        let current = scope.clone();
        let editable = scope.is_some() && state.binding.sound.edit_enabled;
        let modes = [
            (InstrumentText, "Instrument"),
            (AlwaysOn, "Always On"),
            (GlobalOrc, "Global Orchestra"),
            (GlobalSco, "Global Score"),
        ];
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                toolbar()
                    .children(modes.into_iter().map(|(mode, label)| {
                        let scope = current.clone();
                        let button = button(("machine-instrument-field", mode as usize), label);
                        let button = if mode == field {
                            button
                        } else {
                            button.ghost()
                        };
                        button
                            .debug_selector(move || {
                                format!("machine-instrument-field-{}", mode as usize)
                            })
                            .disabled(scope.is_none())
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if let Some(scope) = &scope
                                    && editor.machine_scope_current(scope, window, cx)
                                    && let Some(state) = &mut editor.machine
                                    && mode != state.instrument_field
                                {
                                    state.instrument_field = mode;
                                    editor.presentation += 1;
                                    editor.cancel_object_test(cx);
                                    cx.notify();
                                }
                            }))
                    }))
                    .child(self.edit_code_control(state, scope, cx)),
            )
            .child(self.machine_code(state, field, editable))
    }

    fn machine_code(&self, state: &State, key: MachineTextField, editable: bool) -> Div {
        let field = state.field(key);
        let (id, label) = match key {
            MachineTextField::Code => ("machine-code", "Machine code"),
            MachineTextField::NoteText => ("machine-note-text", "Machine note text"),
            MachineTextField::CommandLine => ("machine-command", "Machine command line"),
            MachineTextField::InstrumentText => ("machine-instrument", "Machine instrument"),
            MachineTextField::AlwaysOn => ("machine-always-on", "Machine always-on code"),
            MachineTextField::GlobalOrc => ("machine-global-orc", "Machine global orchestra"),
            MachineTextField::GlobalSco => ("machine-global-sco", "Machine global score"),
            MachineTextField::Comment => ("machine-comment", "Machine comments"),
        };
        self.viewport
            .element_with(&field.input, label, |editor| editor.readonly(!editable))
            .debug_selector(move || id.into())
    }
}

fn interface(state: &State, editable: bool, cx: &App) -> AnyElement {
    let active = state
        .controls
        .iter()
        .find(|control| control.changed(cx))
        .map(|control| control.parameter);
    let parameters = &state.binding.sound.parameters;
    div()
        .id("machine-private-interface")
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
        .bg(rgb(palette::SURFACE))
        .p(unit(8.))
        .when(parameters.is_empty(), |view| {
            view.text_color(rgb(palette::MUTED))
                .child("No private controls.")
        })
        .children(parameters.iter().enumerate().map(|(index, parameter)| {
            let name = if parameter.name.is_empty() {
                parameter.id.clone()
            } else {
                parameter.name.clone()
            };
            let input = state
                .controls
                .iter()
                .find(|control| control.parameter == index);
            div()
                .flex()
                .items_center()
                .gap(unit(8.))
                .py(unit(3.))
                .child(div().min_w(unit(86.)).child(name))
                .child(if let Some(input) = input {
                    div()
                        .w(unit(88.))
                        .debug_selector(move || format!("machine-control-{index}"))
                        .child(
                            Input::new(&input.input)
                                .readonly(!editable || active.is_some_and(|active| active != index))
                                .h(unit(23.)),
                        )
                } else {
                    div()
                        .text_color(rgb(palette::MUTED))
                        .child(if parameter.enabled {
                            "Automated".to_owned()
                        } else {
                            parameter.value.to_string()
                        })
                })
        }))
        .into_any_element()
}
