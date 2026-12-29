use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::ScoreScriptLanguage;
use gpui_kit::{
    component::{
        Disableable, Sizable, Size,
        button::{Button, ButtonVariants},
        input::Textarea,
    },
    prelude::FluentBuilder,
};

impl Render for SoundObjectEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.painted_machine_cursor = self.machine_cursor(cx);
        let base = div()
            .debug_selector(|| "sound-object-editor".into())
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::CANVAS));
        if !self.has_draft(cx)
            && let Some(clip) = self.render_track_clip(cx)
        {
            return base.child(clip);
        }
        if self.machine.is_some() {
            self.resume_machine_opcodes(window, cx);
            return base.child(self.render_machine(window, cx));
        }
        if self.lines.is_some() {
            return base.child(self.render_lines(window, cx));
        }
        if self.sequencer.is_some() {
            return base.child(self.render_sequencer(window, cx));
        }
        if self.draft.is_none()
            && let Some(binding) = self.project.read(cx).inspected_poly()
        {
            return base.child(self.render_poly(&binding, window, cx));
        }
        let Some(draft) = &self.draft else {
            return base;
        };
        let binding = draft.binding.clone();
        let presentation = self.presentation;
        let input = draft.code.entity_id();
        let readonly = self.readonly(cx);
        let dirty = self.has_draft(cx);
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(6.))
            .px(unit(8.))
            .py(unit(4.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::PANEL_HEADER));
        let mut audio_file = None;
        let (selector, label) = match &draft.binding.content {
            SoundObjectContent::Comment { .. } => {
                if !dirty && self.notice.is_none() {
                    return base.child(
                        self.viewport
                            .element_with(&draft.code, "Comment", |input| input.readonly(readonly))
                            .debug_selector(|| "sound-object-comment".into()),
                    );
                }
                header = header.child("Comment");
                ("sound-object-comment", "Comment")
            }
            SoundObjectContent::AudioFile { file_path, .. } => {
                header = header
                    .child(self.audio_tab(false, cx))
                    .child(self.audio_tab(true, cx));
                if !self.code_tab {
                    audio_file = Some(self.audio_file(file_path, &draft.binding, readonly, cx));
                } else if let Some((_, media)) = &self.audio {
                    let variables = (1..=media.channels)
                        .map(|i| format!("aChannel{i}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    header = header.child(
                        div()
                            .text_color(rgb(palette::MUTED))
                            .truncate()
                            .child(variables),
                    );
                }
                ("sound-object-audio-code", "Csound Post Code")
            }
            SoundObjectContent::External { .. } => {
                if let Some(command) = &draft.command {
                    header = header
                        .child(div().flex_none().child("Command Line:"))
                        .child(
                            div()
                                .debug_selector(|| "sound-object-command".into())
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Textarea::new(command)
                                        .readonly(readonly)
                                        .h(unit(26.))
                                        .aria_label("Command Line")
                                        .blue_text(TextRole::Body),
                                ),
                        );
                }
                let can_test = draft.command.as_ref().is_some_and(|command| {
                    command
                        .read(cx)
                        .text()
                        .chunks()
                        .flat_map(str::chars)
                        .any(|c| !c.is_whitespace())
                }) || draft
                    .code
                    .read(cx)
                    .text()
                    .chunks()
                    .flat_map(str::chars)
                    .any(|c| !c.is_whitespace());
                header = header.child(
                    self.test_button(
                        "external-score-test",
                        self.rendered_scope(&binding, presentation, window, cx)
                            .filter(|scope| can_test && self.current(scope, window, cx))
                            .map(TestScope::Content),
                        cx,
                    ),
                );
                ("sound-object-external", "External Score")
            }
            SoundObjectContent::Script { language, .. } => {
                header = self.script_toolbar(header, draft, *language, readonly, window, cx);
                let label = match language {
                    ScoreScriptLanguage::Python => "Python Score",
                    ScoreScriptLanguage::JavaScript => "JavaScript Score",
                    ScoreScriptLanguage::Clojure => "Clojure Score",
                };
                ("sound-object-script", label)
            }
            SoundObjectContent::LineObject { .. }
            | SoundObjectContent::ZakLineObject { .. }
            | SoundObjectContent::JMask { .. }
            | SoundObjectContent::TrackerObject { .. } => {
                unreachable!("structured editors use their own renderer")
            }
        };
        let test_binding = binding.clone();
        let script = matches!(binding.content, SoundObjectContent::Script { .. });
        base.when(script, |base| {
            base.on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                if test_shortcut(&event.keystroke) {
                    cx.stop_propagation();
                    view.test_script(&test_binding, presentation, window, cx);
                }
            }))
        })
        .child(header.when(dirty, |header| {
            header
                .child(
                    div().debug_selector(|| "sound-object-apply".into()).child(
                        Button::new("sound-object-apply")
                            .with_size(Size::Small)
                            .outline()
                            .blue_label("Apply")
                            .disabled(readonly)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                if let Some(scope) =
                                    view.rendered_scope(&binding, presentation, window, cx)
                                {
                                    cx.emit(Request::Apply(scope));
                                }
                            })),
                    ),
                )
                .child(
                    Button::new("sound-object-cancel")
                        .with_size(Size::Small)
                        .ghost()
                        .blue_label("Cancel")
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if view.presentation == presentation
                                && view
                                    .draft
                                    .as_ref()
                                    .is_some_and(|draft| draft.code.entity_id() == input)
                            {
                                view.reset(window, cx, None);
                            }
                        })),
                )
        }))
        .when_some(self.notice.as_ref(), |base, notice| {
            base.child(
                div()
                    .px(unit(8.))
                    .py(unit(4.))
                    .text_color(rgb(palette::WARNING))
                    .child(notice.clone()),
            )
        })
        .child(match audio_file {
            Some(file) => file,
            None => self
                .viewport
                .element_with(&draft.code, label, |input| input.readonly(readonly))
                .debug_selector(move || selector.into()),
        })
    }
}

impl SoundObjectEditor {
    fn render_poly(&self, binding: &Rc<PolyBinding>, window: &Window, cx: &Context<Self>) -> Div {
        let children = &binding.children;
        let row = |cells: [String; 5]| {
            div()
                .flex()
                .items_center()
                .gap(unit(8.))
                .px(unit(8.))
                .py(unit(3.))
                .border_b_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .children(cells.into_iter().enumerate().map(|(column, cell)| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(matches!(column, 2 | 3), |cell| cell.text_right())
                        .child(cell)
                }))
        };
        div()
            .debug_selector(|| "poly-object-editor".into())
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .blue_text(TextRole::Callout)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(unit(8.))
                    .px(unit(8.))
                    .py(unit(4.))
                    .bg(rgb(palette::PANEL_HEADER))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .when(!children.is_empty(), |header| {
                        header.child(div().text_color(rgb(palette::MUTED)).child(format!(
                            "{} {} across layers",
                            children.len(),
                            if children.len() == 1 {
                                "object"
                            } else {
                                "objects"
                            }
                        )))
                    })
                    .child(div().flex_1())
                    .child(self.test_button(
                        "poly-score-test",
                        self.poly_scope(window, cx).map(TestScope::Poly),
                        cx,
                    )),
            )
            .when(children.is_empty(), |view| {
                view.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(palette::MUTED))
                        .child("PolyObject is empty"),
                )
            })
            .when(!children.is_empty(), |view| {
                view.child(
                    row(["Name", "Type", "Start", "Duration", "Layer"].map(str::to_owned))
                        .bg(rgb(palette::PANEL_HEADER))
                        .text_color(rgb(palette::MUTED)),
                )
                .child(
                    div()
                        .id("poly-score-children")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .children(children.iter().map(|child| {
                            row([
                                child.name.clone(),
                                child
                                    .kind
                                    .rsplit('.')
                                    .next()
                                    .unwrap_or(child.kind)
                                    .to_owned(),
                                format!("{:.2}", child.start_beat),
                                format!("{:.2}", child.duration_beats),
                                child.layer.clone(),
                            ])
                        })),
                )
            })
    }

    fn audio_tab(&self, code: bool, cx: &Context<Self>) -> Div {
        let (id, label) = if code {
            ("sound-object-audio-code-tab", "Csound")
        } else {
            ("sound-object-audio-file-tab", "Audio File")
        };
        let button = Button::new(id).with_size(Size::Small).blue_label(label);
        let button = if self.code_tab == code {
            button.outline()
        } else {
            button.ghost()
        };
        div()
            .debug_selector(move || id.into())
            .child(button.on_click(cx.listener(move |view, _, _, cx| {
                if view.code_tab != code {
                    view.code_tab = code;
                    view.presentation += 1;
                    cx.notify();
                }
            })))
    }

    fn audio_file(
        &self,
        path: &str,
        binding: &Rc<SoundObjectBinding>,
        readonly: bool,
        cx: &Context<Self>,
    ) -> Div {
        let presentation = self.presentation;
        let metadata = self
            .audio
            .as_ref()
            .filter(|(owner, media)| owner == &binding.target && media.path == path)
            .map(|(_, media)| {
                format!(
                    "Duration  {:.3} s    Format  WAV    Channels  {}",
                    media.duration_seconds, media.channels
                )
            });
        let binding = binding.clone();
        div().flex_1().min_h_0().child(
            div()
                .id("audio-file-details")
                .size_full()
                .overflow_y_scroll()
                .px(unit(12.))
                .py(unit(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(unit(8.))
                        .child(div().flex_none().child("Sound File"))
                        .child(
                            div()
                                .debug_selector(|| "sound-object-audio-path".into())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(palette::MUTED))
                                .child(if path.is_empty() {
                                    "No file selected".into()
                                } else {
                                    path.to_owned()
                                }),
                        )
                        .child(
                            div()
                                .debug_selector(|| "sound-object-audio-browse".into())
                                .child(
                                    Button::new("sound-object-audio-browse")
                                        .with_size(Size::Small)
                                        .outline()
                                        .blue_label("Browse…")
                                        .disabled(readonly)
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            if let Some(scope) = view.rendered_scope(
                                                &binding,
                                                presentation,
                                                window,
                                                cx,
                                            ) {
                                                cx.emit(Request::Browse(scope));
                                            }
                                        })),
                                ),
                        ),
                )
                .when_some(self.audio_error.as_ref(), |file, error| {
                    file.child(div().text_color(rgb(palette::WARNING)).child(error.clone()))
                })
                .when_some(metadata, |file, text| {
                    file.child(
                        div()
                            .py(unit(4.))
                            .text_color(rgb(palette::MUTED))
                            .child(text),
                    )
                }),
        )
    }
}
