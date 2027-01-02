use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::{
    Disableable, Sizable, Size as ControlSize,
    button::{Button, ButtonVariants},
    input::{InputEvent, InputState, NumberInput},
};

#[derive(Clone, Copy)]
enum Number {
    Tempo,
    Repeat,
}

impl Number {
    fn value(self, view: &BlueLiveSnapshot) -> i64 {
        match self {
            Self::Tempo => view.tempo,
            Self::Repeat => view.repeat,
        }
    }

    fn upper(self) -> i64 {
        match self {
            Self::Tempo => 300,
            Self::Repeat => 256,
        }
    }

    fn edit(self, value: i64) -> BlueLiveEdit {
        match self {
            Self::Tempo => BlueLiveEdit::SetTempo { tempo: value },
            Self::Repeat => BlueLiveEdit::SetRepeat { repeat: value },
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Tempo => "Tempo",
            Self::Repeat => "Repeat every (quarter-note beats)",
        }
    }
}

pub(super) struct Controls {
    fields: [Entity<InputState>; 2],
    scopes: [Option<Scope>; 2],
    _subscriptions: Vec<Subscription>,
}

impl Controls {
    pub(super) fn new(
        view: Option<&Projection>,
        window: &mut Window,
        cx: &mut Context<BlueLive>,
    ) -> Self {
        let numbers = [Number::Tempo, Number::Repeat];
        let fields = numbers.map(|number| {
            let value = view.map_or(1, |view| number.value(&view.data));
            cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()))
        });
        let subscriptions = numbers
            .iter()
            .zip(&fields)
            .map(|(&number, input)| {
                super::super::listeners::listen(
                    cx,
                    input,
                    window,
                    move |this, input, event, window, cx| {
                        if this.controls.fields[number as usize] != *input
                            || !this.owns_frame(window, cx)
                        {
                            return;
                        }
                        match event {
                            InputEvent::Focus => {
                                this.controls.scopes[number as usize] = this.scope(window, cx)
                            }
                            InputEvent::PressEnter { .. } | InputEvent::Blur
                                if !input.read(cx).is_composing() =>
                            {
                                let committed = this.commit_number(number, window, cx);
                                if committed && matches!(event, InputEvent::Blur) {
                                    this.controls.scopes[number as usize] = None;
                                }
                            }
                            _ => {}
                        }
                    },
                )
            })
            .collect();
        Self {
            fields,
            scopes: [None, None],
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn values(&self, cx: &App) -> [SharedString; 2] {
        self.fields.each_ref().map(|field| field.read(cx).value())
    }

    pub(super) fn restore(
        &self,
        values: [SharedString; 2],
        window: &mut Window,
        cx: &mut Context<BlueLive>,
    ) {
        for (field, value) in self.fields.iter().zip(values) {
            if field.read(cx).value() != value {
                field.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }
}

impl BlueLive {
    // Focus can reach a number before the previous editor's deferred blur.
    // Carry only an untouched field across our own source publication.
    pub(super) fn advance_number_scope(&mut self, cx: &App) {
        let Some(view) = self.projection.as_ref() else {
            return;
        };
        let Some(doc) = document(&self.project, cx) else {
            return;
        };
        for number in [Number::Tempo, Number::Repeat] {
            let index = number as usize;
            let input = self.controls.fields[index].read(cx);
            if let Some(scope) = &mut self.controls.scopes[index]
                && scope.document == view.data.document
                && scope.revision == view.data.revision
                && !input.is_composing()
                && input.value().as_ref() == number.value(&view.data).to_string()
            {
                scope.revision = doc.revision();
            }
        }
    }

    pub(super) fn number_dirty(&self, cx: &App) -> bool {
        self.projection.as_ref().is_some_and(|view| {
            [Number::Tempo, Number::Repeat].into_iter().any(|n| {
                let input = self.controls.fields[n as usize].read(cx);
                self.controls.scopes[n as usize].is_some()
                    && (input.is_composing()
                        || input.value().as_ref() != n.value(&view.data).to_string())
            })
        })
    }

    fn commit_number(
        &mut self,
        number: Number,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = self.projection.as_ref() else {
            return false;
        };
        let base = number.value(&view.data);
        let field = self.controls.fields[number as usize].clone();
        let text = field.read(cx).value();
        let value = text.trim().parse::<i64>().map_or(base, |value| {
            if value == base {
                base
            } else {
                value.clamp(1, number.upper())
            }
        });
        if value != base {
            let Some(scope) = self.controls.scopes[number as usize].clone() else {
                return false;
            };
            if !self.apply(&scope, number.edit(value), window, cx) {
                return false;
            }
            self.controls.scopes[number as usize] = self.scope(window, cx);
        }
        let canonical = value.to_string();
        if canonical.as_str() != text.as_ref() {
            field.update(cx, |input, cx| input.set_value(canonical, window, cx));
        }
        true
    }

    pub(super) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.projection.as_ref() else {
            return;
        };
        for number in [Number::Tempo, Number::Repeat] {
            let field = &self.controls.fields[number as usize];
            let value = number.value(&view.data).to_string();
            if !field.focus_handle(cx).is_focused(window)
                && field.read(cx).value().as_ref() != value
                && self.controls.scopes[number as usize]
                    .as_ref()
                    .is_none_or(|scope| scope.revision == view.data.revision)
            {
                field.update(cx, |field, cx| field.set_value(value, window, cx));
            }
        }
        self.sync_code(window, cx);
    }

    fn number(&self, number: Number) -> impl IntoElement + use<> {
        div()
            .debug_selector(move || match number {
                Number::Tempo => "blue-live-tempo".into(),
                Number::Repeat => "blue-live-interval".into(),
            })
            .w(unit(52.))
            .h(unit(22.))
            .flex_none()
            .child(
                NumberInput::new(&self.controls.fields[number as usize])
                    .with_size(ControlSize::Small)
                    .size_full()
                    .stepper(false)
                    .rounded(unit(3.))
                    .bg(rgb(palette::CANVAS))
                    .border_color(rgb(palette::CONTROL_EDGE))
                    .accessibility_label(number.label()),
            )
    }

    pub(super) fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_none()
            .h(unit(31.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(
                [(false, "Live Space"), (true, "Live Code")].map(|(code, label)| {
                    let active = self.code_tab == code;
                    Button::new(("blue-live-tab", usize::from(code)))
                        .debug_selector(move || format!("blue-live-tab-{label}"))
                        .blue_label(label)
                        .toggled(active)
                        .ghost()
                        .compact()
                        .h_full()
                        .px(unit(14.))
                        .blue_text(TextRole::Body)
                        .text_color(rgb(if active {
                            palette::EMPHASIS
                        } else {
                            palette::MUTED
                        }))
                        .rounded(px(0.))
                        .when(active, |tab| {
                            tab.bg(rgb(palette::SIDEBAR))
                                .font_weight(FontWeight::SEMIBOLD)
                                .border_b_2()
                                .border_color(rgb(palette::FOCUS))
                        })
                        .on_click(Self::after_source_edit(cx, move |live, window, cx| {
                            live.switch_tab(code, window, cx);
                        }))
                }),
            )
    }

    // A Kit button can leave the source editor focused. Settle before
    // taking any snapshot for a user-requested performance.
    fn after_source_edit(
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let panel = cx.weak_entity();
        move |_, window, cx| {
            if let Some(panel) = panel.upgrade()
                && panel.read(cx).owns_frame(window, cx)
                && Self::settle_from_host(&panel, Settlement::Explicit, window, cx)
            {
                panel.update(cx, |live, cx| action(live, window, cx));
            }
        }
    }

    pub(super) fn toolbar(
        &self,
        view: &Projection,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let ready = self.port.as_ref().is_some_and(Port::ready);
        let selected = self.selected_id();
        let repeating = self.repeat.is_some() || (!ready && view.data.repeat_enabled);
        let text = self
            .notice
            .clone()
            .or_else(|| (!ready).then(|| "Turn on Project Audio to trigger Live cells.".into()));
        let status_color = if self.notice.is_some() {
            palette::DANGER
        } else {
            palette::MUTED
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .flex_wrap()
            .gap(unit(12.))
            .px(unit(8.))
            .py(unit(6.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SURFACE))
            .child(label("Tempo").child(self.number(Number::Tempo)))
            .child(
                label("Repeat every")
                    .child(self.number(Number::Repeat))
                    .child("beats"),
            )
            .child(
                button("blue-live-repeat", "Repeat")
                    .toggled(repeating)
                    .when(repeating, |button| {
                        button
                            .bg(rgba(palette::ACCENT))
                            .text_color(rgb(palette::EMPHASIS))
                    })
                    // Publishing an edit cancels Repeat. A Stop click must
                    // never turn into a request to arm a new run.
                    .when_else(
                        self.repeat_active(),
                        |button| {
                            button.on_click(cx.listener(|live, _, window, cx| {
                                if live.repeat_active() {
                                    live.toggle_repeat(window, cx);
                                }
                            }))
                        },
                        |button| button.on_click(Self::after_source_edit(cx, Self::toggle_repeat)),
                    ),
            )
            .child(
                button("blue-live-trigger-selected", "Trigger Selected")
                    .disabled(!ready || selected.is_none())
                    .when(!ready || selected.is_none(), |button| button.opacity(0.5))
                    .on_click(Self::after_source_edit(cx, move |this, window, cx| {
                        if let Some(id) = &selected
                            && this.selected_id().as_ref() == Some(id)
                        {
                            this.trigger(BlueLiveTrigger::Selected(id.clone()), window, cx);
                        }
                    })),
            )
            .child(
                button("blue-live-trigger", "Trigger")
                    .disabled(!ready)
                    .when(!ready, |button| button.opacity(0.5))
                    .on_click(Self::after_source_edit(cx, |this, window, cx| {
                        this.trigger(BlueLiveTrigger::Enabled, window, cx)
                    })),
            )
            .when_some(text, |toolbar, message| {
                toolbar.child(
                    div()
                        .id("blue-live-status")
                        .debug_selector(|| "blue-live-status".into())
                        .role(Role::Status)
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(status_color))
                        .child(format!("○  {message}")),
                )
            })
    }
}

fn label(text: &'static str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(4.))
        .child(text)
}

pub(super) const BUTTON_HEIGHT: f32 = 24.;

pub(super) fn button(id: &'static str, title: impl Into<SharedString>) -> Button {
    button_frame(id).blue_label(title)
}

pub(super) fn button_frame(id: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .compact()
        .flex_none()
        .h(unit(BUTTON_HEIGHT))
        .px(unit(10.))
        .rounded_sm()
        .bg(rgb(palette::SIDEBAR))
        .blue_text(TextRole::Body)
        .text_color(rgb(palette::MUTED))
}

#[cfg(test)]
mod tests {
    use crate::{
        test_support::{SINE, open_score},
        workbench::PanelKey,
    };
    use gpui_kit::{self as gpui, Modifiers, TestAppContext, VisualTestContext};
    use serde_json::Value;

    fn state(view: &mut VisualTestContext, label: &str, property: &str) -> Value {
        let tree: Value = view.update(|window, cx| {
            // Refresh the cached dock subtree for a current AccessKit snapshot.
            window.refresh();
            window.draw(cx).clear(cx);
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
        });
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|node| &node["aria"])
            .find(|aria| aria["label"] == label && aria.get(property).is_some())
            .unwrap_or_else(|| panic!("missing {property} on {label}"))[property]
            .clone()
    }

    #[gpui::test]
    fn blue_live_reports_selected_tab_and_repeat_preference(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.activate_panel(PanelKey::BlueLive, window, cx)
            })
        });
        view.run_until_parked();
        view.simulate_accessibility_activation();
        assert_eq!(state(&mut view, "Live Space", "toggled"), "True");
        assert_eq!(state(&mut view, "Live Code", "toggled"), "False");
        assert_eq!(state(&mut view, "Repeat", "toggled"), "False");

        let repeat = view.debug_bounds("blue-live-repeat").unwrap().center();
        view.simulate_click(repeat, Modifiers::default());
        view.run_until_parked();
        assert_eq!(state(&mut view, "Repeat", "toggled"), "True");

        let code = view
            .debug_bounds("blue-live-tab-Live Code")
            .unwrap()
            .center();
        view.simulate_click(code, Modifiers::default());
        view.run_until_parked();
        assert_eq!(state(&mut view, "Live Space", "toggled"), "False");
        assert_eq!(state(&mut view, "Live Code", "toggled"), "True");
    }
}
