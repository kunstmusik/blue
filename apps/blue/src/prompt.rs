//! Native decisions and Blue’s in-window prompt for Linux and destructive replacements.
//! Use GPUI’s prompt slot to preserve close guards and focus restoration.
use crate::style::{BlueTypography, DialogActionRole as Emphasis, TextRole, palette, unit};
use gpui_kit::{component::ActiveTheme, prelude::FluentBuilder, *};

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{answer_revert, check_prompt_focus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Cancel,
    Discard,
    Commit,
}

pub(crate) enum Pending {
    Apply,
    Save,
}

impl Pending {
    pub(crate) fn ask(
        self,
        message: &str,
        detail: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = Decision> + use<> {
        let (discard, commit) = match self {
            Self::Apply => ("Discard", "Apply"),
            Self::Save => ("Don't Save", "Save"),
        };
        // Windows defaults to the first choice. GPUI on macOS explicitly
        // targets the last non-cancel button for initial keyboard focus.
        let choices = [
            (Decision::Cancel, PromptButton::cancel("Cancel")),
            (Decision::Discard, PromptButton::new(discard)),
            (Decision::Commit, PromptButton::new(commit)),
        ];
        let buttons = choices.each_ref().map(|(_, button)| button.clone());
        let drawn = cx.has_global::<InWindowPrompts>();
        if drawn {
            use_overlay(
                cx,
                choices
                    .each_ref()
                    .map(|(action, _)| match action {
                        Decision::Cancel => Emphasis::Neutral,
                        Decision::Discard => Emphasis::Danger,
                        Decision::Commit => Emphasis::Primary,
                    })
                    .to_vec(),
            );
        }
        let reply = window.prompt(PromptLevel::Warning, message, Some(detail), &buttons, cx);
        if drawn {
            use_overlay(cx, Vec::new());
        }
        async move {
            reply
                .await
                .ok()
                .and_then(|index| choices.get(index))
                .map_or(Decision::Cancel, |(action, _)| *action)
        }
    }
}

pub(crate) fn confirm_revert(
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    confirm_replacement(
        "Revert to last saved version?",
        "Unsaved changes to this project will be lost.",
        "Cancel",
        "Revert",
        window,
        cx,
    )
}

/// Only an explicit second choice authorizes replacing unsaved work.
pub(crate) fn confirm_replacement(
    message: &'static str,
    detail: &'static str,
    keep: &'static str,
    replace: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    // Neither native two-button ordering guarantees safe Return and Space.
    // GPUI consumes the builder synchronously and stores the resulting view
    // on this window. Restore the platform default before awaiting a reply.
    let choices = [
        (PromptButton::cancel(keep), Emphasis::Neutral),
        (PromptButton::new(replace), Emphasis::Danger),
    ];
    use_overlay(cx, choices.iter().map(|(_, role)| *role).collect());
    let reply = window.prompt(
        PromptLevel::Warning,
        message,
        Some(detail),
        &choices.map(|(button, _)| button),
        cx,
    );
    if cx.has_global::<InWindowPrompts>() {
        use_overlay(cx, Vec::new());
    } else {
        cx.reset_prompt_builder();
    }
    async move { matches!(reply.await, Ok(1)) }
}

const PROMPT_CONTEXT: &str = "BluePrompt";

pub(crate) fn guard_keys(cx: &mut App) {
    // Keep Kit's Root traversal from taking focus before our raw key
    // handlers can reject repeated downs and honor a pending Escape.
    cx.bind_keys([
        KeyBinding::new("tab", NoAction {}, Some(PROMPT_CONTEXT)),
        KeyBinding::new("shift-tab", NoAction {}, Some(PROMPT_CONTEXT)),
    ]);
    // Bindings run before on_key_down. Only allow the prompt's own
    // navigation and activation keys through to normal dispatch.
    cx.intercept_keystrokes(|event, window, cx| {
        if window.has_active_prompt() && !prompt_key(&event.keystroke) {
            cx.stop_propagation();
        }
    })
    .detach();
}

struct InWindowPrompts;
impl Global for InWindowPrompts {}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn install(cx: &mut App) {
    cx.set_global(InWindowPrompts);
    use_overlay(cx, Vec::new());
}

fn use_overlay(cx: &mut App, emphasis: Vec<Emphasis>) {
    cx.set_prompt_builder(move |_, message, detail, choices, handle, window, cx| {
        let view = cx.new(|cx: &mut Context<PromptView>| {
            let focus = cx.focus_handle();
            let blur = cx.on_blur(&focus, window, |view, _, _| view.reset_keys());
            let activation = cx.observe_window_activation(window, |view, window, _| {
                if !window.is_window_active() {
                    view.reset_keys();
                }
            });
            let cancel = choices.iter().position(PromptButton::is_cancel);
            // An arbitrary first or last action can grant access or discard work.
            let selected = cancel.or_else(|| {
                choices
                    .iter()
                    .position(|b| matches!(b, PromptButton::Ok(_)))
            });
            PromptView {
                focus,
                _subscriptions: [blur, activation],
                down: Vec::new(),
                armed: None,
                geometry: None,
                message: message.to_owned(),
                detail: detail.map(str::to_owned),
                choices: choices.to_vec(),
                emphasis: emphasis.clone(),
                cancel,
                selected,
                scroll: ScrollHandle::new(),
                message_scroll: ScrollHandle::new(),
            }
        });
        handle.with_view(view, window, cx)
    });
}

fn prompt_key(key: &Keystroke) -> bool {
    let modifiers = key.modifiers;
    modifiers.number_of_modifiers() == 0
        && matches!(
            key.key.as_str(),
            "enter" | "escape" | "space" | "pageup" | "pagedown" | "left" | "right"
        )
        || key.key == "tab" && modifiers.number_of_modifiers() == u8::from(modifiers.shift)
}

struct PromptView {
    _subscriptions: [Subscription; 2],
    down: Vec<String>,
    armed: Option<(String, usize)>,
    geometry: Option<(Size<Pixels>, Pixels)>,
    focus: FocusHandle,
    message: String,
    detail: Option<String>,
    choices: Vec<PromptButton>,
    emphasis: Vec<Emphasis>,
    cancel: Option<usize>,
    selected: Option<usize>,
    scroll: ScrollHandle,
    message_scroll: ScrollHandle,
}

impl Focusable for PromptView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EventEmitter<PromptResponse> for PromptView {}

impl PromptView {
    fn cancelling(&self) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|(pressed, _)| pressed == "escape")
    }

    fn reset_keys(&mut self) {
        self.down.clear();
        self.armed = None;
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let key = &event.keystroke;
        // X11 can send multiple non-held downs before a single release.
        if event.is_held
            || !prompt_key(key)
            // Escape owns the decision until release, even if Return overlaps it.
            || self.cancelling()
            || self.down.contains(&key.key)
            || self.choices.is_empty()
        {
            return;
        }
        self.down.push(key.key.clone());
        self.armed = None;
        let answer = match key.key.as_str() {
            "pageup" | "pagedown" | "left" | "right" => {
                let bounds = self.message_scroll.bounds().size;
                let mut offset = self.message_scroll.offset();
                match key.key.as_str() {
                    "pageup" => offset.y += bounds.height * 0.8,
                    "pagedown" => offset.y -= bounds.height * 0.8,
                    "left" => offset.x += bounds.width * 0.8,
                    _ => offset.x -= bounds.width * 0.8,
                }
                self.message_scroll.set_offset(offset);
                cx.notify();
                return;
            }
            "escape" => self.cancel,
            "enter" | "space" => self.selected,
            "tab" => {
                let n = self.choices.len();
                let index = if key.modifiers.shift {
                    (self.selected.unwrap_or(0) + n - 1) % n
                } else {
                    self.selected.map_or(0, |i| (i + 1) % n)
                };
                self.selected = Some(index);
                self.scroll.scroll_to_item(index);
                cx.notify();
                return;
            }
            _ => None,
        };
        self.armed = answer.map(|index| (key.key.clone(), index));
    }

    fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let key = &event.keystroke;
        self.down.retain(|pressed| pressed != &key.key);
        if self
            .armed
            .as_ref()
            .is_some_and(|(pressed, _)| *pressed == key.key)
            && let Some((_, index)) = self.armed.take()
            && self.focus.is_focused(window)
            // X11 reports current modifiers on release. Once unmodified
            // Escape arms Cancel, pressing Shift must not drop that decision.
            && (key.key == "escape" || prompt_key(key))
        {
            cx.emit(PromptResponse(index));
        }
    }
}

impl Render for PromptView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let geometry = (window.viewport_size(), window.rem_size());
        // Reveal the initial safe choice and recheck after resize or zoom.
        // Allow deliberate scrolling between those changes.
        if self.geometry.replace(geometry) != Some(geometry)
            && let Some(index) = self.selected
        {
            self.scroll.scroll_to_item(index);
        }
        let rem = window.rem_size();
        let height = window.viewport_size().height;
        let width = unit(360.)
            .to_pixels(rem)
            .min(window.viewport_size().width * 0.95);
        // Each action reserves four units per side for a separate focus ring.
        // Adjacent rings supply the eight-unit gap between the button faces.
        let inset = unit(18.).to_pixels(rem).min(width * 0.05);
        let mut needed = inset * 2. + px(2.);
        for choice in &self.choices {
            let label = choice.label();
            let mut run = window.text_style().to_run(label.len());
            run.font = font(cx.theme().font_family.clone());
            let line = window.text_system().layout_line(
                label.clone(),
                unit(TextRole::Body.size()).to_pixels(rem),
                &[run],
                None,
            );
            needed += (line.width.ceil() + unit(32.).to_pixels(rem) + px(2.))
                .max(unit(76.).to_pixels(rem))
                + unit(8.).to_pixels(rem);
        }
        let stacked = needed > width;
        let buttons = self.choices.iter().enumerate().map(|(index, choice)| {
            let selected = self.selected == Some(index);
            let (fill, hover, edge) = self
                .emphasis
                .get(index)
                .copied()
                .unwrap_or_default()
                .colors();
            let button = div()
                .id(("prompt-choice", index))
                .debug_selector(move || format!("prompt-{index}"))
                .role(accesskit::Role::Button)
                .aria_label(choice.label().clone())
                .when(selected, |row| row.aria_active_descendant())
                .when(!stacked, |button| button.min_w(unit(76.)))
                .min_h(unit(32.))
                .flex()
                .items_center()
                .justify_center()
                .px(if stacked { unit(4.) } else { unit(16.) })
                .rounded(unit(6.))
                .border_1()
                .border_color(rgb(if selected { palette::BORDER } else { edge }))
                .bg(rgb(fill))
                .text_color(rgb(palette::DIALOG_LABEL))
                .hover(move |s| s.bg(rgb(hover)))
                .cursor_pointer()
                .child(crate::style::measured(choice.label().clone()))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    if this.cancelling() {
                        return;
                    }
                    // GPUI can deliver a click after another button is released.
                    if let ClickEvent::Mouse(mouse) = event
                        && (mouse.down.button != MouseButton::Left
                            || mouse.up.button != MouseButton::Left)
                    {
                        return;
                    }
                    cx.emit(PromptResponse(index));
                }));
            div()
                .flex_none()
                .when(stacked, |row| row.w_full())
                .rounded(unit(10.))
                .border_2()
                .border_color(rgb(if selected {
                    palette::DIALOG_FOCUS
                } else {
                    palette::DIALOG_FOOTER
                }))
                .p((unit(4.).to_pixels(rem) - px(2.)).max(px(0.)))
                .child(button)
        });

        // Occlude at the ancestor, before background capture can consume a
        // press. Stopping only the completed click leaves mouse-down exposed.
        div()
            .size_full()
            .occlude()
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                if !this.cancelling() {
                    this.armed = None;
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .bg(rgb(palette::DIALOG_SCRIM).opacity(0.5))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("blue-prompt")
                    .key_context(PROMPT_CONTEXT)
                    .track_focus(&self.focus)
                    .role(accesskit::Role::Dialog)
                    .aria_label(self.message.clone())
                    .debug_selector(|| "prompt-frame".into())
                    .w(width)
                    .max_h(height * 0.95)
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .rounded(unit(8.))
                    .bg(rgb(palette::DIALOG_BACKGROUND))
                    .text_color(rgb(palette::FOREGROUND))
                    .font_family(cx.theme().font_family.clone())
                    .blue_text(TextRole::Body)
                    .font_weight(FontWeight::NORMAL)
                    .child(
                        div()
                            .id("prompt-message")
                            .debug_selector(|| "prompt-message".into())
                            .min_h_0()
                            .px(inset + unit(4.).to_pixels(rem))
                            .py(unit(18.).to_pixels(rem).min(height * 0.05))
                            .max_h(height * 0.42)
                            .overflow_scroll()
                            .track_scroll(&self.message_scroll)
                            .child(
                                div()
                                    .debug_selector(|| "prompt-title".into())
                                    .blue_text(TextRole::Title2)
                                    .font_weight(FontWeight::BOLD)
                                    .child(crate::style::observed(
                                        "prompt-title",
                                        self.message.clone(),
                                    )),
                            )
                            .children(self.detail.clone().map(|detail| {
                                div()
                                    .debug_selector(|| "prompt-detail".into())
                                    .mt(unit(8.))
                                    .text_color(rgb(palette::MUTED))
                                    .child(crate::style::observed(
                                        "prompt-detail",
                                        crate::style::measured(detail),
                                    ))
                            })),
                    )
                    .child(
                        div()
                            .id("prompt-choices")
                            .debug_selector(|| "prompt-choices".into())
                            .flex()
                            .when(stacked, |row| row.flex_col())
                            .when(!stacked, |row| row.justify_end())
                            .px(inset)
                            .py(unit(10.).to_pixels(rem).min(height * 0.03))
                            .rounded_b(unit(7.))
                            .border_t_1()
                            .border_color(rgb(palette::DIALOG_DIVIDER))
                            .bg(rgb(palette::DIALOG_FOOTER))
                            .flex_none()
                            .max_h(height * 0.5)
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .children(buttons),
                    ),
            )
    }
}
