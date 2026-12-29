use super::*;
use crate::engine::MachineApplyStatus;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Icon, IconName, Sizable, Size,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        live_region::LiveRegion,
        menu::{DropdownMenu, PopupMenuItem},
        spinner::Spinner,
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
        .blue_label(label)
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

fn audio_status(status: &MachineApplyStatus) -> Option<&'static str> {
    match status {
        MachineApplyStatus::Applying => Some("Applying instrument"),
        MachineApplyStatus::Pending => Some("Instrument changes pending"),
        MachineApplyStatus::PendingBusy => Some("Modified. Wait for the previous Apply to finish."),
        MachineApplyStatus::Failed(_) => Some("Instrument failed to apply"),
        MachineApplyStatus::NeedsPlay(_) => Some("Instrument changes need the next Play"),
        MachineApplyStatus::Applied => Some("Instrument applied"),
        _ => None,
    }
}

fn audio_message(status: &MachineApplyStatus) -> Option<&str> {
    match status {
        MachineApplyStatus::Delayed(message)
        | MachineApplyStatus::Failed(message)
        | MachineApplyStatus::NeedsPlay(message) => Some(message),
        _ => None,
    }
}

/// The reason an Apply did not reach the sound, above the editor body.
fn audio_problem(message: String, cx: &Context<SoundObjectEditor>) -> Div {
    div()
        .debug_selector(|| "machine-audio-message".into())
        .flex()
        .items_start()
        .gap(unit(8.))
        .px(unit(8.))
        .py(unit(6.))
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(rgb(palette::PANEL_HEADER))
        .child(
            Icon::new(IconName::CircleAlert)
                .size(unit(16.))
                .mt(unit(2.))
                .flex_shrink_0()
                .text_color(cx.theme().warning),
        )
        .child(
            div()
                .id("machine-audio-problem")
                .flex_1()
                .min_w_0()
                .max_h(unit(80.))
                .overflow_y_scroll()
                .child(LiveRegion::new("machine-audio-problem-text", message)),
        )
        .child(
            Button::new("machine-audio-dismiss")
                .ghost()
                .compact()
                .size(unit(20.))
                .p_0()
                .icon(
                    Icon::new(IconName::Close)
                        .size(unit(16.))
                        .text_color(cx.theme().muted_foreground),
                )
                .debug_selector(|| "machine-audio-dismiss".into())
                .tooltip("Dismiss audio message")
                .accessibility_label("Dismiss audio message")
                .on_click(cx.listener(|editor, _, _, cx| {
                    let message = editor
                        .machine_apply_status(cx)
                        .as_ref()
                        .and_then(audio_message)
                        .map(str::to_owned);
                    if let Some(state) = &mut editor.machine {
                        state.dismissed_audio = message;
                        cx.notify();
                    }
                })),
        )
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
        .dropdown_menu(move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            options.iter().copied().fold(menu, |menu, value| {
                let scope = scope.clone();
                let owner = owner.clone();
                menu.item(
                    PopupMenuItem::element(move |_, _| {
                        crate::style::popup::label(name(value))
                            .debug_selector(move || format!("{id}-{}", name(value)))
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
        let dirty = self.machine_dirty(cx);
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
                            .disabled(!editable || (dirty && tab != state.tab))
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if let Some(scope) = &scope
                                    && editor.machine_scope_current(scope, window, cx)
                                    && !editor.machine_dirty(cx)
                                    && let Some(state) = &mut editor.machine
                                {
                                    if let Some(draft) = &mut state.automation {
                                        draft.cancel_drag();
                                    }
                                    state.tab = tab;
                                    editor.presentation += 1;
                                    editor.cancel_object_test(cx);
                                    editor.sync_machine_mount(cx);
                                    editor.sync_machine_opcodes(None, window, cx);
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
        let audio = self.machine_apply_status(cx);
        let audio_message = audio.as_ref().and_then(audio_message).map(str::to_owned);
        let expanded = audio_message.is_some() && audio_message != state.dismissed_audio;
        if let Some(status) = &audio {
            if let Some(message) = audio_message.clone().filter(|_| !expanded) {
                bar = bar.child(
                    button("machine-audio-show", "")
                        .debug_selector(|| "machine-audio-show".into())
                        .icon(Icon::new(IconName::CircleAlert).text_color(cx.theme().warning))
                        .tooltip(message)
                        .accessibility_label("Show audio message")
                        .on_click(cx.listener(|editor, _, _, cx| {
                            if let Some(state) = &mut editor.machine {
                                state.dismissed_audio = None;
                                cx.notify();
                            }
                        })),
                );
            }
            bar = bar.child(self.apply_audio_button(status, scope.clone(), cx));
        }

        let body = match state.tab {
            Tab::Interface => div()
                .id("machine-private-interface")
                .debug_selector(|| "machine-private-interface".into())
                .flex_1()
                .min_h_0()
                .min_w_0()
                .flex()
                .flex_col()
                .child(self.machine_surface.clone())
                .into_any_element(),
            Tab::Score => self.machine_score(state, &scope, cx).into_any_element(),
            Tab::Instrument => self
                .machine_instrument(state, &scope, cx)
                .into_any_element(),
            Tab::Automation => self.machine_automation(state, &scope, cx),
            Tab::Udo => self.machine_udo_view(state, &scope, cx).into_any_element(),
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
            .blue_text(TextRole::Callout)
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
            .when_some(audio_message.filter(|_| expanded), |editor, message| {
                editor.child(audio_problem(message, cx))
            })
            .child(body)
    }

    fn apply_audio_button(
        &self,
        status: &MachineApplyStatus,
        scope: Option<Scope>,
        cx: &Context<Self>,
    ) -> Div {
        let text = audio_status(status);
        let available = can_apply(status);
        let title = if *status == MachineApplyStatus::Unavailable {
            Some("Start a compatible playback pass that includes this Machine.")
        } else {
            text
        };
        let badge = match status {
            MachineApplyStatus::Pending | MachineApplyStatus::PendingBusy => {
                Some(("Modified", "machine-audio-modified", palette::PRIMARY))
            }
            MachineApplyStatus::Applying | MachineApplyStatus::Delayed(_) => {
                Some(("Applying", "machine-audio-applying", palette::PRIMARY))
            }
            MachineApplyStatus::Failed(_) => {
                Some(("Failed", "machine-audio-failed", palette::DANGER))
            }
            MachineApplyStatus::NeedsPlay(_) => {
                Some(("Next Play", "machine-audio-next-play", palette::MUTED))
            }
            _ => None,
        };
        let mark = match status {
            MachineApplyStatus::Applying => {
                Some(Spinner::new().with_size(Size::XSmall).into_any_element())
            }
            MachineApplyStatus::Pending | MachineApplyStatus::PendingBusy => Some(
                div()
                    .size(unit(6.))
                    .rounded_full()
                    .bg(cx.theme().primary)
                    .into_any_element(),
            ),
            MachineApplyStatus::Applied => Some(
                Icon::new(IconName::Check)
                    .size(unit(12.))
                    .text_color(cx.theme().success)
                    .into_any_element(),
            ),
            _ => None,
        };
        div()
            .flex()
            .items_center()
            .gap(unit(4.))
            .when_some(badge, |row, (label, selector, color)| {
                row.child(
                    div()
                        .flex_none()
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(color))
                        .debug_selector(move || selector.into())
                        .child(label),
                )
            })
            .child(
                div()
                    .capture_key_down(cx.listener(|editor, event: &KeyDownEvent, window, cx| {
                        if event.is_held {
                            return;
                        }
                        match event.keystroke.key.as_str() {
                            "enter" => editor.capture_machine_apply(
                                Some(KeyboardButton::Enter),
                                window,
                                cx,
                            ),
                            "space" => editor.capture_machine_apply(
                                Some(KeyboardButton::Space),
                                window,
                                cx,
                            ),
                            _ => {}
                        }
                    }))
                    .capture_any_mouse_down(cx.listener(
                        |editor, event: &MouseDownEvent, window, cx| {
                            if event.button == MouseButton::Left {
                                editor.capture_machine_apply(None, window, cx);
                            }
                        },
                    ))
                    .child(
                        Button::new("machine-apply-audio")
                            .outline()
                            .compact()
                            .h(unit(22.))
                            .px(unit(6.))
                            .py_0()
                            .debug_selector(|| "machine-apply-audio".into())
                            .track_focus(&self.apply_audio_focus)
                            .accessibility_label("Apply to Audio")
                            .when_some(title, |button, title| button.tooltip(title))
                            .disabled(scope.is_none() || !available)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(unit(6.))
                                    .children(mark)
                                    .child(crate::style::control_text("Apply to Audio")),
                            )
                            .on_click(cx.listener(|editor, event: &ClickEvent, window, cx| {
                                let key = match event {
                                    ClickEvent::Keyboard(event) => Some(event.button),
                                    ClickEvent::Mouse(_) => None,
                                    ClickEvent::Touch(_) => return,
                                };
                                if let Some((pressed, scope, request)) =
                                    editor.machine.as_mut().and_then(|state| state.press.take())
                                    && key == pressed
                                    && editor.machine_scope_current(&scope, window, cx)
                                    && editor.machine_apply_current(&request, cx)
                                    && !window.has_active_dialog(cx)
                                {
                                    if let Some(state) = &mut editor.machine {
                                        state.dismissed_audio = None;
                                    }
                                    cx.emit(Request::Machine(scope, Action::ApplyAudio(request)));
                                }
                            })),
                    ),
            )
            .children(text.map(|text| {
                LiveRegion::new("machine-audio-status", text)
                    .absolute()
                    .size_0()
                    .overflow_hidden()
            }))
    }

    pub(super) fn edit_code_control(
        &self,
        state: &State,
        scope: &Option<Scope>,
        cx: &Context<Self>,
    ) -> Checkbox {
        let scope = scope.clone();
        Checkbox::new("machine-edit-code")
            .debug_selector(|| "machine-edit-code".into())
            .blue_label("Edit code")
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
