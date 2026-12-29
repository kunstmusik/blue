//! The group spacer owns this modal even when there is no row to edit.
//! The original document, group and Score frame must survive until Apply.
use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    dialog::{DialogEntrance, DialogId},
    input::{Input, InputEvent, InputState},
};

const FIELD: &str = "Step length (beats)";

impl Menu {
    pub(super) fn step_length(&self, group: String, length: u32) -> PopupMenuItem {
        let scope = self.scope.clone();
        self.item(command("Set Step Length…"), move |score, window, cx| {
            if score.pattern_draft_blocked(cx) {
                file_drop::refuse(file_drop::PENDING, window, cx);
                return;
            }
            if score.stroke.is_some() {
                return;
            }
            // Transfer ownership before the popup's deferred dismissal.
            drop(score.structure_popup.take());
            let menu = Menu::new(cx.weak_entity(), scope.clone(), score.structure_generation);
            let group = group.clone();
            window.focus(&score.layer_focus, cx);
            StepLength::open(menu, group, length, window, cx);
        })
    }
}

struct StepLength {
    menu: Menu,
    group: String,
    input: Entity<InputState>,
    dialog: Option<DialogId>,
    cancel: FocusHandle,
}

fn parse(value: &str) -> Option<i64> {
    let value = value.trim();
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<i32>().ok().filter(|&n| n > 0).map(i64::from)
}

impl StepLength {
    fn open(
        menu: Menu,
        group: String,
        length: u32,
        window: &mut Window,
        cx: &mut Context<Timeline>,
    ) {
        let score = cx.entity();
        let form = cx.new(|cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(length.to_string()));
            cx.subscribe_in(&input, window, |s, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => s.apply(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
            cx.observe_in(&score, window, |s, _, window, cx| {
                if !s.current(window, cx) {
                    s.close(window, cx);
                }
            })
            .detach();
            Self {
                menu,
                group,
                input,
                dialog: None,
                cancel: cx.focus_handle().tab_stop(true),
            }
        });
        let content = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let ok = content.downgrade();
            let cancel = ok.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(332.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .p_0()
                .rounded(unit(8.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(move |_, w, cx| {
                    let _ = ok.update(cx, |s, cx| {
                        if s.cancel.is_focused(w) {
                            s.close(w, cx);
                        } else {
                            s.apply(w, cx);
                        }
                    });
                    false
                })
                .on_cancel(move |_, w, cx| {
                    let _ = cancel.update(cx, |s, cx| s.close(w, cx));
                    false
                })
                .child(content.clone())
        });
        form.update(cx, |s, cx| {
            s.dialog = Some(id);
            s.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        });
    }

    fn current(&self, window: &Window, cx: &App) -> bool {
        self.menu.timeline.upgrade().is_some_and(|score| {
            let score = score.read(cx);
            score.structure_generation == self.menu.generation
                && score.structure_current(&self.menu.scope, window, cx)
                && !score.inline_draft_blocked(cx)
                && score.stroke.is_none()
                && score.audio_gesture.is_none()
                && score.timing_rows.drag_axis().is_none()
                && score
                    .groups
                    .iter()
                    .any(|g| g.key.to_opaque_id() == self.group && g.pattern_beats_length.is_some())
        })
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || !window.is_window_active() || self.input.read(cx).is_composing()
        {
            return;
        }
        if !self.current(window, cx) {
            self.close(window, cx);
            return;
        }
        if self
            .menu
            .timeline
            .upgrade()
            .is_some_and(|t| t.read(cx).pattern_draft_blocked(cx))
        {
            file_drop::refuse(file_drop::PENDING, window, cx);
            return;
        }
        let Some(length) = parse(&self.input.read(cx).value()) else {
            return;
        };
        self.close(window, cx);
        let _ = self.menu.timeline.update(cx, |score, cx| {
            if let Some(history) = score.project.read(cx).history() {
                let edit = LayerEdit::SetPatternBeatsLength { length };
                let patch = history.document().layer_patch(self.group.clone(), edit);
                cx.emit(ProjectOperation::Layer(patch));
            }
        });
    }
}

impl Render for StepLength {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let invalid = parse(&self.input.read(cx).value()).is_none();
        div()
            .flex()
            .flex_col()
            .gap(unit(12.))
            .p(unit(16.))
            .blue_text(TextRole::Body)
            .child(
                div()
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .child("Set Step Length"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(palette::MUTED))
                            .child(FIELD),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "pattern-step-beats".into())
                            .child(
                                Input::new(&self.input)
                                    .aria_label(FIELD)
                                    .blue_text(TextRole::Body),
                            ),
                    ),
            )
            .child(
                div()
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .when(invalid, |el| {
                        el.debug_selector(|| "pattern-step-error".into())
                            .text_color(rgb(palette::DANGER))
                    })
                    .child("Enter a whole number from 1 to 2,147,483,647."),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        Button::new("pattern-step-cancel")
                            .blue_label("Cancel")
                            .track_focus(&self.cancel)
                            .debug_selector(|| "pattern-step-cancel".into())
                            .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
                    )
                    .child(
                        Button::new("pattern-step-apply")
                            .primary()
                            .blue_label("Apply")
                            .disabled(invalid)
                            .debug_selector(|| "pattern-step-apply".into())
                            .on_click(cx.listener(|s, _, w, cx| s.apply(w, cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn step_length_requires_positive_decimal_digits_in_the_xml_range() {
        assert_eq!(parse(" 01 "), Some(1));
        assert_eq!(parse("2147483647"), Some(2147483647));
        for bad in ["", " ", "0", "-1", "+1", "1.5", "abc", "1e2", "2147483648"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }
}
