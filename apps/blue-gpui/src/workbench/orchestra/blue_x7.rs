//! Orchestra owns the selected page and transient envelope gesture. Durable
//! edits carry the assignment, document and revision to Workbench.
mod algorithm;
mod envelope;
mod observation;
mod sysex;

use super::{BeginField, FieldKind, Orchestra, code_frame, code_repository, menu::Scope};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    project::{Command, InstrumentTab, ProjectEditor},
    style::{palette, unit},
};
use blue_data::project::{
    ArrangementEdit, BlueX7Control, BlueX7Edit, BlueX7View, InstrumentTarget,
};
use gpui_kit::{
    base::{Disableable, Tab, Tabs},
    component::{
        Icon, IconName,
        button::{Button, ButtonRounded},
        input::{Editor as TextEditor, Textarea},
        menu::{DropdownMenu, PopupMenu},
        scroll::ScrollableElement,
    },
    prelude::FluentBuilder,
    *,
};

pub(super) const KIND: &str = "blue.orchestra.BlueX7";
const WAVEFORMS: &[&str] = &[
    "Triangle",
    "Saw Down",
    "Saw Up",
    "Square",
    "Sine",
    "Sample & Hold",
];
const CURVES: &[&str] = &["-LIN", "-EXP", "+EXP", "+LIN"];
const MODES: &[&str] = &["Ratio (Freq)", "Fixed (Hz)"];

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Section {
    #[default]
    Global,
    Operators,
    Pitch,
    Csound,
}

pub(super) struct Editor {
    target: Option<String>,
    voice: Option<BlueX7View>,
    section: Section,
    operator: u8,
    observation: observation::Observation,
    envelope: envelope::Gesture,
}

impl Editor {
    pub(super) fn new(cx: &mut Context<Orchestra>) -> Self {
        Self {
            target: None,
            voice: None,
            section: Section::Global,
            operator: 0,
            observation: Default::default(),
            envelope: envelope::Gesture::new(cx),
        }
    }

    pub(super) fn field_value(&self, voice: &BlueX7View, control: &BlueX7Control) -> Option<i64> {
        if let Some(value) = self.effective(control) {
            Some(value)
        } else if control.key == "lfo.pitchModulationSensitivity" {
            self.shared_display(voice.operator_pms)
        } else {
            Some(control.value)
        }
    }

    fn shared_display(&self, values: [i64; 6]) -> Option<i64> {
        values
            .iter()
            .all(|value| *value == values[0])
            .then_some(values[0])
    }

    pub(super) fn visible(&self) -> bool {
        self.target.is_some()
    }

    pub(super) fn sync(&mut self, project: &ProjectEditor, edited: Option<&str>) {
        let target = edited.filter(|id| project.row_of(id).is_some_and(|row| row.kind == KIND));
        if self.target.as_deref() != target {
            self.target = target.map(str::to_owned);
            self.section = Section::Global;
            self.operator = 0;
        }
        self.voice = target.and_then(|id| project.history()?.document().blue_x7(id).ok());
        self.page_changed();
    }
}

#[derive(Clone)]
struct Target {
    scope: Scope,
    id: String,
}

impl Target {
    fn current(&self, orchestra: &Orchestra, window: &Window, cx: &App) -> bool {
        self.scope.current(orchestra, window, cx)
            && orchestra.target(orchestra.project.read(cx)) == Some(self.id.as_str())
    }

    fn edit(&self, edit: BlueX7Edit, cx: &mut Context<Orchestra>) {
        cx.emit(self.scope.operation(ArrangementEdit::BlueX7 {
            target: self.id.clone(),
            edit,
        }));
    }

    fn set(&self, key: &str, value: i64, cx: &mut Context<Orchestra>) {
        self.edit(
            BlueX7Edit::SetControl {
                key: key.into(),
                value,
            },
            cx,
        );
    }
}

struct View<'a, 'cx> {
    orchestra: &'a Orchestra,
    cx: &'a Context<'cx, Orchestra>,
    target: Target,
    voice: &'a BlueX7View,
    wide: bool,
}

impl Orchestra {
    pub(super) fn blue_x7_editor(
        &self,
        row: &InstrumentTarget,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let panel = div()
            .debug_selector(|| "blue-x7-editor".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .p(unit(16.))
            .gap(unit(12.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND));
        let Some(scope) = Scope::new(self, window, cx) else {
            return panel;
        };
        let Some(voice) = &self.blue_x7.voice else {
            return panel.child(label("The selected BlueX7 voice is unavailable."));
        };
        let view = View {
            orchestra: self,
            cx,
            target: Target {
                scope,
                id: row.id.clone(),
            },
            voice,
            wide: self.split.editor_width(window) >= 620.,
        };
        let mut tabs = Tabs::new("blue-x7-sections")
            .flex()
            .flex_wrap()
            .flex_none()
            .gap(unit(4.));
        for (selector, label, section) in [
            ("tab-global", "Voice & Global", Section::Global),
            ("tab-operators", "Operators", Section::Operators),
            ("tab-pitch", "Pitch Envelope", Section::Pitch),
            ("tab-csound", "Csound", Section::Csound),
        ] {
            let target = view.target.clone();
            tabs = tabs.child(
                tab(selector, label, self.blue_x7.section == section).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if target.current(this, window, cx) && !this.finish_blue_x7_press(cx) {
                            this.blue_x7.envelope.active = None;
                            if this.blue_x7.section != section {
                                this.blue_x7.section = section;
                                this.blue_x7.page_changed();
                            }
                            cx.notify();
                        }
                    },
                )),
            );
        }
        let content = match self.blue_x7.section {
            Section::Global => view.common().child(view.lfo()),
            Section::Operators => view.operators(window),
            Section::Pitch => view.pitch(window),
            Section::Csound => view.csound(),
        };
        let content = if self.blue_x7.section == Section::Csound {
            content.into_any_element()
        } else {
            div()
                .id(("blue-x7-section", self.blue_x7.section as usize))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .min_w_0()
                .pr(unit(4.))
                .overflow_y_scroll()
                .child(content)
                .overflow_scrollbar()
                .into_any_element()
        };
        panel.child(view.header(row)).child(tabs).child(content)
    }
}

impl View<'_, '_> {
    fn header(&self, row: &InstrumentTarget) -> Div {
        let enabled = !row.enabled;
        let toggle = self.target.clone();
        let import = self.target.clone();
        let project = self.orchestra.project.read(self.cx);
        let can_replay = !project.pending(self.cx) && !self.orchestra.field_dirty(self.cx);
        let history = project.history();
        let undo = can_replay && history.is_some_and(|history| history.undo_label().is_some());
        let redo = can_replay && history.is_some_and(|history| history.redo_label().is_some());
        let import_enabled = self.orchestra.copy_ready(&row.id, self.cx);
        let comments = project.editor_of(&row.id, InstrumentTab::Comments);
        // A Track instrument has no enabled switch.
        let switchable = self.orchestra.track.is_none();
        let name = self.orchestra.field_input(FieldKind::BlueX7Name, &row.id);
        let name = self.field(
            "blue-x7-name",
            "Instrument Name",
            row.name.clone(),
            FieldKind::BlueX7Name,
            name,
            false,
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(unit(12.))
            .pb(unit(12.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(unit(12.))
                    .child(
                        row_with_gap(8.)
                            .child(label("Name:").font_weight(FontWeight::BOLD))
                            .child(
                                div()
                                    .w(unit(154.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name),
                            ),
                    )
                    .children(switchable.then(|| {
                        check("blue-x7-enabled", "Enabled", Some(row.enabled), false).on_click(
                            self.cx.listener(move |this, _, window, cx| {
                                if toggle.current(this, window, cx) {
                                    cx.emit(toggle.scope.operation(ArrangementEdit::SetEnabled {
                                        target: toggle.id.clone(),
                                        enabled,
                                    }));
                                }
                            }),
                        )
                    }))
                    .children(comments.map(|input| {
                        row_with_gap(8.).child(label("Comment:")).child(
                            field_frame()
                                .debug_selector(|| "blue-x7-comment".into())
                                .w(unit(192.))
                                .bg(rgb(palette::SURFACE))
                                .child(
                                    TextEditor::new(input)
                                        .aria_label("Instrument Comment")
                                        .h(unit(24.))
                                        .w_full()
                                        .px_0()
                                        .py_0()
                                        .blue_text(TextRole::Body)
                                        .appearance(false),
                                ),
                        )
                    })),
            )
            .child(
                row_with_gap(8.)
                    .child(
                        action("blue-x7-import", "Import SysEx…", !import_enabled)
                            .when(!import_enabled, |button| {
                                button.tooltip("Finish the pending edit before importing a voice.")
                            })
                            .on_click(self.cx.listener(move |this, _, window, cx| {
                                if import.current(this, window, cx) {
                                    this.blue_x7_import(import.id.clone(), window, cx);
                                }
                            })),
                    )
                    .child(
                        row_with_gap(0.)
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .bg(rgb(palette::SURFACE))
                            .child(self.history_button("blue-x7-undo", "Undo", Command::Undo, undo))
                            .child(div().w(px(1.)).h(unit(16.)).bg(rgb(palette::SURFACE_EDGE)))
                            .child(self.history_button(
                                "blue-x7-redo",
                                "Redo",
                                Command::Redo,
                                redo,
                            )),
                    ),
            )
    }

    fn history_button(
        &self,
        id: &'static str,
        text: &'static str,
        command: Command<'static>,
        enabled: bool,
    ) -> Button {
        let target = self.target.clone();
        action(id, text, !enabled)
            .border_0()
            .on_click(self.cx.listener(move |this, _, window, cx| {
                if target.current(this, window, cx)
                    && let Some(owner) = this.owner.upgrade()
                {
                    let command = if matches!(command, Command::Undo) {
                        Command::Undo
                    } else {
                        Command::Redo
                    };
                    let target = target.clone();
                    let view = cx.weak_entity();
                    window.defer(cx, move |window, cx| {
                        if view
                            .upgrade()
                            .is_some_and(|view| target.current(view.read(cx), window, cx))
                        {
                            owner
                                .update(cx, |owner, cx| owner.project_command(command, window, cx));
                        }
                    });
                }
            }))
    }

    fn common(&self) -> Div {
        let (_, algorithm) = self.control("common.algorithm");
        let transpose = self.shown(self.control("common.transpose").1) - 24;
        let algorithm_number = self.shown(algorithm);
        // The modal can outlast the pass. Highlight the saved algorithm there
        // while the inline topology follows confirmed automation.
        let diagram = self.diagram_button("blue-x7-diagram", "Diagram", algorithm.value);
        let fields = div()
            .when_else(self.wide, |el| el.flex_1(), |el| el.w_full().flex_none())
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(12.))
            .child(
                self.grid(
                    [
                        labeled(
                            "Algorithm (1–32)",
                            row_with_gap(4.)
                                .child(div().flex_1().min_w_0().child(self.choice(
                                    "common.algorithm",
                                    (1..=32).map(|n| format!("Algorithm {n}")),
                                )))
                                .child(diagram),
                        ),
                        self.number_as(
                            "common.transpose",
                            format!("Key Transpose ({transpose:+} st)"),
                            -24,
                        ),
                        self.number("common.feedback", "Feedback (0–7)"),
                    ],
                    3,
                    12.,
                ),
            )
            .child(labeled(
                "Shared Sync & PMS",
                row_with_gap(8.)
                    .flex_wrap()
                    .child(self.toggle("common.oscillatorKeySync", "Sync"))
                    .child(
                        row_with_gap(4.).child(label("PMS")).child(
                            div()
                                .w(unit(56.))
                                .child(self.numeric("lfo.pitchModulationSensitivity", 0)),
                        ),
                    ),
            ));

        let topology = div()
            .flex_none()
            .w(unit(144.))
            .flex()
            .flex_col()
            .items_center()
            .gap(unit(8.))
            .p(unit(8.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::BACKGROUND))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Algorithm {algorithm_number}")),
                    )
                    .child(
                        self.diagram_button("blue-x7-change-algorithm", "Change…", algorithm.value)
                            .px_0()
                            .border_0()
                            .bg(rgb(palette::BACKGROUND))
                            .text_color(rgb(palette::PRIMARY)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(unit(120.))
                    .h(unit(126.))
                    .px(unit(6.))
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .bg(rgb(palette::SURFACE).opacity(0.4))
                    .child(algorithm::diagram(algorithm_number, 112., Some(self))),
            );
        div().flex().flex_col().gap(unit(16.)).child(
            panel("COMMON & ALGORITHMS")
                .child(
                    div()
                        .flex()
                        .gap(unit(16.))
                        .items_start()
                        .when(!self.wide, |row| row.flex_col().w_full())
                        .child(topology)
                        .child(fields),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(4.))
                        .pt(unit(8.))
                        .border_t_1()
                        .border_color(rgba(palette::DIVIDER))
                        .child(label("Operator Output Enables (1–6)"))
                        .child(row_with_gap(8.).flex_wrap().children((1..=6).map(|i| {
                            let key = format!("operator.{i}.enabled");
                            let (_, control) = self.control(&key);
                            let on = self.shown(control) != 0;
                            self.set_button(
                                &key,
                                format!("Op {i}: {}", if on { "ON" } else { "OFF" }),
                                i64::from(!on),
                                on,
                            )
                        }))),
                ),
        )
    }

    fn lfo(&self) -> Div {
        panel("LOW FREQUENCY OSCILLATOR (LFO)").child(self.grid(
            [
                self.number("lfo.speed", "Speed (0–99)"),
                self.number("lfo.delay", "Delay (0–99)"),
                self.number("lfo.pitchModulationDepth", "PMD (0–99)"),
                self.number("lfo.amplitudeModulationDepth", "AMD (0–99)"),
                labeled(
                    "Waveform",
                    self.choice("lfo.wave", WAVEFORMS.iter().copied()),
                ),
                labeled("Sync", self.toggle("lfo.sync", "Key Sync")),
            ],
            6,
            12.,
        ))
    }

    fn operators(&self, window: &Window) -> Div {
        let selected = self.orchestra.blue_x7.operator;
        let key = |field| format!("operator.{}.{field}", selected + 1);
        let number = |field, label| self.number(&key(field), label);
        let select = |field, text, labels: &'static [&'static str]| {
            labeled(text, self.choice(&key(field), labels.iter().copied()))
        };
        let mut tabs = Tabs::new("blue-x7-operators")
            .when(!self.wide, |tabs| tabs.w_full())
            .flex()
            .flex_wrap()
            .gap(unit(4.));
        for i in 0..6 {
            let target = self.target.clone();
            let on = self.shown(self.control(&format!("operator.{}.enabled", i + 1)).1) != 0;
            let text = format!("Op {}{}", i + 1, if on { "" } else { " (Muted)" });
            tabs = tabs.child(
                tab(format!("blue-x7-operator-{}", i + 1), text, selected == i).on_click(
                    self.cx.listener(move |this, _, window, cx| {
                        if target.current(this, window, cx) && !this.finish_blue_x7_press(cx) {
                            this.blue_x7.envelope.active = None;
                            if this.blue_x7.operator != i {
                                this.blue_x7.operator = i;
                                this.blue_x7.page_changed();
                            }
                            cx.notify();
                        }
                    }),
                ),
            );
        }
        panel_body()
            .child(
                row_with_gap(8.)
                    .flex_wrap()
                    .justify_between()
                    .pb(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(heading("OPERATORS"))
                    .child(tabs),
            )
            .child(self.grid(
                [
                    select("oscillatorMode", "Mode", MODES),
                    number("frequencyCoarse", "Freq Coarse (0–31)"),
                    number("frequencyFine", "Freq Fine (0–99)"),
                    number("detune", "Detune (-7..+7)"),
                    labeled(
                        "Oscillator Sync",
                        self.toggle("common.oscillatorKeySync", "Sync"),
                    ),
                ],
                5,
                12.,
            ))
            .child(self.grid(
                [
                    number("outputLevel", "Output Level (0–99)"),
                    number("velocitySensitivity", "Velocity Sens (0–7)"),
                    number("amplitudeModulationSensitivity", "AM Sensitivity (0–3)"),
                    self.number("lfo.pitchModulationSensitivity", "PM Sensitivity (0–7)"),
                ],
                4,
                12.,
            ))
            .child(inset("Keyboard Level & Rate Scaling").child(self.grid(
                [
                    number("breakpoint", "Breakpoint (0–99)"),
                    select("curveLeft", "Curve Left", CURVES),
                    number("depthLeft", "Depth Left (0–99)"),
                    select("curveRight", "Curve Right", CURVES),
                    number("depthRight", "Depth Right (0–99)"),
                    number("keyboardRateScaling", "Rate Scaling (0–7)"),
                ],
                6,
                8.,
            )))
            .child(self.envelope(Some(selected), window))
    }

    fn pitch(&self, window: &Window) -> Div {
        panel("PITCH ENVELOPE GENERATOR (PEG)").child(self.envelope(None, window))
    }

    fn csound(&self) -> Div {
        panel("POST CODE").flex_1().min_h_0().child(
            div().flex().flex_col().gap(unit(6.)).flex_1().min_h_0()
                .child(label("Post-processing code executed after the FM orchestra (e.g. mixer output, panning, effects):"))
                .children(self.orchestra.project.read(self.cx).editor_of(&self.target.id, InstrumentTab::Body)
                    .map(|input| {
                        let source = input.clone();
                        let target = self.target.id.clone();
                        code_frame()
                            .py(unit(8.))
                            .on_action(self.cx.listener(
                                move |this, action: &code_repository::InsertSnippet, window, cx| {
                                    if action.matches(&source, window, cx) {
                                        this.choose_snippet(action, &source, InstrumentTab::Body, &target, window, cx);
                                    }
                                },
                            ))
                            .child(
                                self.orchestra.viewport.element_with(input, "Csound Post Code", |editor| {
                                    let editor = editor.appearance(false).bg(rgb(super::EDITOR_FILL)).line_height(unit(18.2));
                                    code_repository::offer(editor, input)
                                }).debug_selector(|| "bluex7-post-code".into()),
                            )
                    })),
        )
    }

    fn grid<const N: usize>(&self, children: [Div; N], columns: usize, gap: f32) -> Div {
        // Rows have equal columns. Constrained sections keep two controls
        // per row and scroll vertically when labels wrap.
        let columns = if self.wide { columns } else { 2 };
        let mut source = children.into_iter();
        let rows = (0..N.div_ceil(columns)).map(|_| {
            let mut row = div().flex().gap(unit(gap));
            for _ in 0..columns {
                row = row.child(div().flex_1().min_w_0().children(source.next()));
            }
            row
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(gap))
            .children(rows)
    }

    fn shown(&self, control: &BlueX7Control) -> i64 {
        self.orchestra
            .blue_x7
            .effective(control)
            .unwrap_or(control.value)
    }

    fn control(&self, key: &str) -> (usize, &BlueX7Control) {
        self.voice
            .controls
            .iter()
            .enumerate()
            .find(|(_, control)| control.key == key)
            .expect("BlueX7 projection includes every editor control")
    }

    fn number(&self, key: &str, text: impl Into<SharedString>) -> Div {
        self.number_as(key, text, 0)
    }

    fn number_as(&self, key: &str, text: impl Into<SharedString>, offset: i64) -> Div {
        labeled(text, self.numeric(key, offset))
    }

    fn numeric(&self, key: &str, offset: i64) -> Stateful<Div> {
        let (index, control) = self.control(key);
        let kind = FieldKind::BlueX7Control(index, offset);
        let value = self.orchestra.blue_x7.field_value(self.voice, control);
        self.field(
            key,
            &control.label,
            value.map_or_else(|| "mixed".to_owned(), |value| (value + offset).to_string()),
            kind,
            self.orchestra.field_input(kind, &self.target.id),
            control.automated,
        )
    }

    fn field(
        &self,
        id: &str,
        name: &str,
        value: String,
        kind: FieldKind,
        input: Option<&Entity<gpui_kit::component::input::TextareaState>>,
        automated: bool,
    ) -> Stateful<Div> {
        let selector = id.to_owned();
        let target = self.target.clone();
        let frame = field_frame()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone());
        if let Some(input) = input {
            return frame.border_color(rgb(palette::PRIMARY)).child(
                Textarea::new(input)
                    .aria_label(name.to_owned())
                    .h(unit(24.))
                    .w_full()
                    .px_0()
                    .py_0()
                    .blue_text(TextRole::Body)
                    .appearance(false),
            );
        }
        frame
            .role(Role::Button)
            .aria_label(format!(
                "{name}, {value}{}",
                if automated { ", automated" } else { "" }
            ))
            .child(div().truncate().child(value))
            .when(!automated, |el| {
                el.tab_index(0)
                    .cursor_text()
                    .focus_visible(|el| el.border_color(rgb(palette::FOCUS)))
                    .on_click(self.cx.listener(move |this, _, window, cx| {
                        if target.current(this, window, cx) {
                            cx.emit(BeginField(kind, target.id.clone()));
                        }
                    }))
            })
            .when(automated, |el| el.opacity(0.55))
    }

    fn choice(
        &self,
        key: &str,
        labels: impl IntoIterator<Item = impl Into<SharedString>>,
    ) -> AnyElement {
        let (_, control) = self.control(key);
        let items: Vec<SharedString> = labels.into_iter().map(Into::into).collect();
        let value = self.shown(control);
        let min = control.min;
        let text = items
            .get((value - min) as usize)
            .cloned()
            .unwrap_or_default();
        let target = self.target.clone();
        let weak = self.cx.weak_entity();
        let key = key.to_owned();
        let selector = key.clone();
        action(key.clone(), text, control.automated)
            .w_full()
            .justify_between()
            .px(unit(8.))
            .bg(rgb(palette::BACKGROUND))
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(unit(13.))
                    .text_color(rgb(palette::MUTED)),
            )
            .debug_selector(move || selector.clone())
            .dropdown_menu(move |menu: PopupMenu, popup_window, _| {
                let mut menu = crate::menus::bounded_popup(menu, popup_window);
                for (i, label) in items.iter().cloned().enumerate() {
                    let value = min + i as i64;
                    let target = target.clone();
                    let weak = weak.clone();
                    let key = key.clone();
                    menu = menu.item(crate::style::popup::item(label).on_click(
                        move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if target.current(this, window, cx) {
                                    target.set(&key, value, cx);
                                }
                            });
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }

    fn toggle(&self, key: &str, text: &'static str) -> Stateful<Div> {
        let (_, control) = self.control(key);
        let displayed = if let Some(value) = self.orchestra.blue_x7.effective(control) {
            Some(value != 0)
        } else if key == "common.oscillatorKeySync" {
            self.orchestra
                .blue_x7
                .shared_display(self.voice.operator_sync)
                .map(|value| value != 0)
        } else {
            Some(control.value != 0)
        };
        let checked = if key == "common.oscillatorKeySync"
            && self.orchestra.blue_x7.section == Section::Operators
        {
            Some(self.voice.operator_sync[self.orchestra.blue_x7.operator as usize] != 0)
        } else {
            displayed
        };
        let value = i64::from(checked != Some(true));
        let target = self.target.clone();
        let key = key.to_owned();
        check(key.clone(), text, displayed, control.automated).when(!control.automated, |el| {
            el.on_click(self.cx.listener(move |this, _, window, cx| {
                if target.current(this, window, cx) {
                    target.set(&key, value, cx);
                }
            }))
        })
    }

    fn set_button(&self, key: &str, text: String, value: i64, selected: bool) -> Button {
        let (_, control) = self.control(key);
        let target = self.target.clone();
        let selector = key.to_owned();
        let key = key.to_owned();
        action(key.clone(), text, control.automated)
            .h(unit(24.))
            .px(unit(12.))
            .debug_selector(move || selector.clone())
            .when(selected, |button| {
                button
                    .bg(rgb(palette::PRIMARY))
                    .text_color(rgb(palette::ON_PRIMARY))
                    .border_color(rgb(palette::PRIMARY))
            })
            .on_click(self.cx.listener(move |this, _, window, cx| {
                if target.current(this, window, cx) {
                    target.set(&key, value, cx);
                }
            }))
    }
}

fn row_with_gap(gap: f32) -> Div {
    div().flex().items_center().min_w_0().gap(unit(gap))
}

fn heading(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::BOLD).child(text.into())
}

fn panel_body() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::SURFACE).opacity(0.4))
        .p(unit(12.))
        .gap(unit(12.))
}

fn panel(title: &'static str) -> Div {
    panel_body().child(
        heading(title)
            .pb(unit(4.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE)),
    )
}

fn inset(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .p(unit(8.))
        .rounded(unit(4.))
        .border_1()
        .border_color(rgba(palette::DIVIDER))
        .bg(rgb(palette::BACKGROUND).opacity(0.4))
        .child(heading(title))
}

fn label(text: impl Into<SharedString>) -> Div {
    div().text_color(rgb(palette::MUTED)).child(text.into())
}

fn labeled(text: impl Into<SharedString>, field: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(unit(4.))
        .child(label(text))
        .child(field)
}

fn field_frame() -> Div {
    div()
        .flex()
        .items_center()
        .min_w_0()
        .h(unit(26.))
        .px(unit(8.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .rounded(unit(4.))
        .bg(rgb(palette::BACKGROUND))
}

fn action(id: impl Into<SharedString>, text: impl Into<SharedString>, disabled: bool) -> Button {
    let id = id.into();
    let selector = id.clone();
    Button::new(id)
        .debug_selector(move || selector.to_string())
        .blue_label(text)
        .disabled(disabled)
        .h(unit(26.))
        .px(unit(10.))
        .blue_text(TextRole::Body)
        .text_color(rgb(palette::FOREGROUND))
        .bg(rgb(palette::SURFACE))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .rounded(ButtonRounded::Small)
}

fn tab(id: impl Into<SharedString>, text: impl Into<SharedString>, selected: bool) -> Tab {
    let id = id.into();
    let text = text.into();
    let selector = id.clone();
    Tab::new(id)
        .debug_selector(move || selector.to_string())
        .accessibility_label(text.clone())
        .selected(selected)
        .flex_none()
        .h(unit(28.))
        .px(unit(12.))
        .rounded(unit(4.))
        .blue_text(TextRole::Body)
        .cursor_pointer()
        .when_else(
            selected,
            |tab| {
                tab.bg(rgb(palette::PRIMARY))
                    .text_color(rgb(palette::ON_PRIMARY))
                    .font_weight(FontWeight::MEDIUM)
            },
            |tab| {
                tab.bg(rgb(palette::SURFACE).opacity(0.6))
                    .text_color(rgb(palette::MUTED))
                    .hover(|el| {
                        el.bg(rgb(palette::SURFACE))
                            .text_color(rgb(palette::BRIGHT))
                    })
            },
        )
        .focus_visible(|el| el.border_1().border_color(rgb(palette::FOCUS)))
        .child(text)
}

fn check(
    id: impl Into<SharedString>,
    text: &'static str,
    checked: Option<bool>,
    disabled: bool,
) -> Stateful<Div> {
    let id = id.into();
    let selector = id.clone();
    row_with_gap(6.)
        .id(id)
        .debug_selector(move || selector.to_string())
        .h(unit(26.))
        .role(Role::CheckBox)
        .aria_label(text)
        .aria_toggled(match checked {
            Some(true) => Toggled::True,
            Some(false) => Toggled::False,
            None => Toggled::Mixed,
        })
        .when_else(
            disabled,
            |el| el.opacity(0.55),
            |el| el.cursor_pointer().tab_index(0),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(unit(13.))
                .flex_none()
                .rounded(unit(2.))
                .border_1()
                .when_else(
                    checked == Some(true),
                    |el| {
                        el.bg(rgb(palette::PRIMARY))
                            .border_color(rgb(palette::PRIMARY))
                            .child(
                                Icon::new(IconName::Check)
                                    .size(unit(12.))
                                    .text_color(rgb(palette::ON_PRIMARY)),
                            )
                    },
                    |el| {
                        el.bg(rgb(palette::BACKGROUND))
                            .border_color(rgb(palette::MUTED))
                            .when(checked.is_none(), |el| {
                                el.child(div().w(unit(7.)).h(unit(2.)).bg(rgb(palette::PRIMARY)))
                            })
                    },
                ),
        )
        .child(text)
}
