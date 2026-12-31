use super::{Console, Kind, Language};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon, Sizable, Size as ControlSize,
        button::{Button, ButtonVariants},
        input::Textarea,
    },
    prelude::FluentBuilder as _,
    *,
};

// Language prompt colors from the Electron console.
const JAVASCRIPT_PROMPT: u32 = 0xf0b35a;
const PYTHON_PROMPT: u32 = 0x70a7d8;
const CLOJURE_PROMPT: u32 = 0xc783c9;

impl Language {
    fn prompt(self) -> &'static str {
        match self {
            Self::JavaScript => "js>",
            Self::Python => ">>>",
            Self::Clojure => "user=>",
        }
    }

    fn prompt_color(self) -> u32 {
        match self {
            Self::JavaScript => JAVASCRIPT_PROMPT,
            Self::Python => PYTHON_PROMPT,
            Self::Clojure => CLOJURE_PROMPT,
        }
    }
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unavailable = self.unavailable();
        let status: SharedString = match () {
            _ if unavailable.is_some() => "○ Runtime unavailable".into(),
            _ if self.busy => "● Running…".into(),
            _ if self.failed => "⚠ Runtime error".into(),
            _ if self.worker.is_some() => format!("● Connected · {}", self.title).into(),
            _ => format!("○ Ready to start · {}", self.title).into(),
        };
        let enabled = unavailable.is_none() && !self.pending_clear && self.host.is_some();

        div()
            .id("repl-console")
            .debug_selector(|| "repl-console".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(rgb(palette::CANVAS))
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .flex_none()
                    .min_h(unit(40.))
                    .px(unit(12.))
                    .gap(unit(12.))
                    .flex()
                    .items_center()
                    .bg(rgb(palette::SURFACE))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .blue_text(TextRole::Callout)
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(rgb(palette::BRIGHT))
                            .child(self.language.title()),
                    )
                    .child(
                        div()
                            .id("repl-status")
                            .debug_selector(|| "repl-status".into())
                            .role(Role::Status)
                            .flex_1()
                            .truncate()
                            .text_color(rgb(palette::MUTED))
                            .child(status),
                    )
                    .when(self.busy, |bar| {
                        bar.child(
                            toolbar_button("repl-stop", "Cancel evaluation", IconName::Square)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        )
                    })
                    .child(
                        toolbar_button("repl-reset", "Reset interpreter", IconName::RotateCcw)
                            .disabled(!enabled)
                            .on_click(cx.listener(|this, _, _, cx| this.reset(cx))),
                    )
                    .child(
                        toolbar_button("repl-clear", "Clear console", IconName::Trash).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.transcript.clear();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("repl-transcript")
                    .debug_selector(|| "repl-transcript".into())
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(unit(12.))
                    .py(unit(8.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .blue_text(TextRole::Body)
                    .children(self.transcript.iter().map(|(kind, text)| {
                        let text = div()
                            .min_w_0()
                            .text_color(rgb(match kind {
                                Kind::Error => palette::DANGER,
                                Kind::Status => palette::MUTED,
                                Kind::Command | Kind::Output => palette::FOREGROUND,
                            }))
                            .child(text.clone());
                        match kind {
                            Kind::Command => self
                                .row()
                                .child(self.prompt())
                                .child(text.debug_selector(|| "repl-command".into())),
                            _ => self.row().pl(unit(self.prompt_indent())).child(text),
                        }
                    }))
                    .child(
                        self.row()
                            .items_start()
                            .child(self.prompt().debug_selector(|| "repl-live-prompt".into()))
                            .when_some(unavailable, |row, message| {
                                row.child(div().text_color(rgb(palette::MUTED)).child(message))
                            })
                            .when(unavailable.is_none(), |row| {
                                row.child(
                                    Textarea::new(&self.input)
                                        // Kit pads multiline text internally even without its frame.
                                        .with_size(ControlSize::XSmall)
                                        .ml(-ControlSize::XSmall.input_px())
                                        .aria_label(format!("{} command", self.language.title()))
                                        .disabled(!enabled)
                                        .appearance(false)
                                        .bordered(false)
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .blue_text(TextRole::Body)
                                        .min_w_0()
                                        .flex_1(),
                                )
                            }),
                    ),
            )
    }
}

impl Console {
    fn row(&self) -> Div {
        div().flex().items_start().gap(unit(7.)).min_w_0()
    }

    fn prompt(&self) -> Div {
        div()
            .flex_none()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.language.prompt_color()))
            .child(self.language.prompt())
    }

    fn prompt_indent(&self) -> f32 {
        // A 13px monospace prompt with the same gap as the editable row.
        self.language.prompt().len() as f32 * 7.8 + 7.
    }
}

fn toolbar_button(id: &'static str, label: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .ghost()
        .compact()
        .size(unit(28.))
        .icon(Icon::new(icon).size(unit(14.)))
        .tooltip(label)
        .accessibility_label(label)
}
