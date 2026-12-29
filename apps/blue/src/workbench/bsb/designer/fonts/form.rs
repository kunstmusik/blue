use super::{BsbEdit, BsbFont, BsbProperty, BsbSurface, Draft, Scope};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    style::{palette, unit},
    workbench::{Workbench, listeners},
};
use gpui_kit::{
    component::{
        IndexPath, Sizable, Size, WindowExt,
        button::{Button, ButtonRounded, ButtonVariants},
        dialog::DialogId,
        dock::DockArea,
        input::{InputEvent, InputState, NumberInput},
        select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState},
    },
    prelude::FluentBuilder,
    *,
};

const STYLES: [&str; 4] = ["Plain", "Bold", "Italic", "Bold Italic"];
const RAISED: u32 = 0x111a2d;

type Families = SearchableVec<Family>;
type Styles = Vec<StyleChoice>;

#[derive(Clone)]
struct StyleChoice(&'static str);

impl SelectItem for StyleChoice {
    type Value = &'static str;

    fn title(&self) -> SharedString {
        self.0.into()
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(
            crate::style::control_text(self.0)
                .truncate()
                .into_any_element(),
        )
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        crate::style::control_text(self.0).truncate()
    }
}

#[derive(Clone)]
struct Family {
    name: SharedString,
    face: SharedString,
}

impl SelectItem for Family {
    type Value = Self;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &Self::Value {
        self
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(self.text().into_any_element())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.text()
    }
}

impl PartialEq for Family {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Family {
    fn text(&self) -> Div {
        crate::style::control_text(self.name.clone())
            .min_w_0()
            .truncate()
            .font_family(self.face.clone())
    }
}

fn families(mut names: Vec<String>, authored: &str) -> (Vec<Family>, IndexPath) {
    let authored_face = names
        .iter()
        .find(|family| family.eq_ignore_ascii_case(authored))
        .cloned()
        .unwrap_or_else(|| "Roboto".into());
    names.retain(|name| !name.is_empty());
    names.extend(["Roboto".into(), authored.to_owned()]);
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    names.dedup();
    let mut selected = IndexPath::default();
    let families = names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let face = if name == authored {
                selected = IndexPath::default().row(index);
                authored_face.clone()
            } else {
                name.clone()
            };
            Family {
                name: name.into(),
                face: face.into(),
            }
        })
        .collect();
    (families, selected)
}

pub(super) struct Chooser {
    scope: Scope,
    dialog: Option<DialogId>,
    family: Entity<SelectState<Families>>,
    size: Entity<InputState>,
    style: Entity<SelectState<Styles>>,
    cancel_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

pub(super) enum WatchHost {
    Instrument {
        owner: Entity<Workbench>,
        area: Entity<DockArea>,
    },
    Definition(Entity<Draft>),
}

impl Chooser {
    pub(super) fn new(
        scope: Scope,
        surface: &Entity<BsbSurface>,
        host: WatchHost,
        authored: BsbFont,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (families, selected) = families(window.text_system().all_font_names(), &authored.name);
        let family = cx.new(|cx| {
            SelectState::new(SearchableVec::new(families), Some(selected), window, cx)
                .searchable(true)
        });
        let index = usize::try_from(authored.style)
            .ok()
            .filter(|&i| i < STYLES.len());
        let style = cx.new(|cx| {
            SelectState::new(
                STYLES.map(StyleChoice).to_vec(),
                Some(IndexPath::default().row(index.unwrap_or(0))),
                window,
                cx,
            )
        });
        let size = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(authored.size.to_string())
                .min(1.)
                .max(200.)
        });
        let family_event = cx.subscribe(&family, |_, _, _: &SelectEvent<Families>, cx| cx.notify());
        let style_event = cx.subscribe(&style, |_, _, _: &SelectEvent<Styles>, cx| cx.notify());
        let size_event =
            listeners::listen(
                cx,
                &size,
                window,
                |form, _, event, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => form.confirm_key(window, cx),
                    _ => {}
                },
            );
        let selection = cx.observe_in(surface, window, |form, _, window, cx| {
            form.dismiss_if_stale(window, cx);
        });
        let activation = cx.observe_window_activation(window, |form, window, cx| {
            form.dismiss_if_stale(window, cx);
        });
        let mut subscriptions = vec![family_event, style_event, size_event, selection, activation];
        match host {
            WatchHost::Instrument { owner, area } => {
                subscriptions.push(cx.observe_in(&owner, window, |form, _, window, cx| {
                    form.dismiss_if_stale(window, cx);
                }));
                subscriptions.push(cx.observe_in(&area, window, |form, _, window, cx| {
                    form.dismiss_if_stale(window, cx);
                }));
            }
            WatchHost::Definition(draft) => {
                subscriptions.push(cx.observe_in(&draft, window, |form, _, window, cx| {
                    form.dismiss_if_stale(window, cx);
                }));
            }
        }
        Self {
            scope,
            dialog: None,
            family,
            size,
            style,
            cancel_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn opened(&mut self, id: DialogId, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(id);
        let family_focus = self.family.focus_handle(cx);
        window.focus(&family_focus, cx);
    }

    fn dismiss_if_stale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active()
            || !self
                .scope
                .surface
                .upgrade()
                .is_some_and(|surface| self.scope.current(surface.read(cx), window, cx))
        {
            self.finish(false, window, cx);
        }
    }

    pub(super) fn confirm_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish(!self.cancel_focus.is_focused(window), window, cx);
    }

    pub(super) fn finish(&mut self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        if apply && self.size.read(cx).is_composing() {
            return;
        }
        let Some(id) = self.dialog.take() else {
            return;
        };
        if !self.scope.in_host(window, cx) {
            return;
        }
        // Closing by ID keeps the Kit focus stack correct even if a second
        // dialog appeared while this draft was open.
        window.close_dialog_by_id(id, cx);
        if !apply || !window.is_window_active() {
            return;
        }
        let Some(family) = self.family.read(cx).selected_value() else {
            return;
        };
        let edit = BsbEdit::SetProperty {
            widget: self.scope.target.widget.clone(),
            property: BsbProperty::Font {
                family: family.name.to_string(),
                size: font_size(&self.size.read(cx).value()),
                style: self.style_index(cx) as i64,
            },
        };
        let _ = self.scope.surface.update(cx, |surface, cx| {
            if self.scope.current(surface, window, cx) {
                surface.design_edit(&self.scope.target.binding, edit, window, cx);
            }
        });
    }

    fn style_index(&self, cx: &App) -> usize {
        let value = self.style.read(cx).selected_value().copied();
        STYLES
            .iter()
            .position(|&style| Some(style) == value)
            .unwrap_or(0)
    }
}

fn font_size(value: &str) -> i64 {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map_or(12, |value| value.round().clamp(1., 200.) as i64)
}

impl Render for Chooser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.family.read(cx).selected_value();
        let (name, face) = selected
            .map(|family| (family.name.clone(), family.face.clone()))
            .unwrap_or_else(|| ("Roboto".into(), "Roboto".into()));
        let size = self.size.read(cx).value();
        let style = self.style_index(cx);
        let preview_size = font_size(&size) as f32;
        div()
            .debug_selector(|| "bsb-font-dialog".into())
            .flex()
            .flex_col()
            .gap(unit(16.))
            .pt(unit(8.))
            .blue_text(TextRole::Body)
            .child(
                div()
                    .flex()
                    .gap(unit(12.))
                    .child(
                        column("FONT").flex_1().min_w_0().child(
                            control("bsb-font-family").child(
                                Select::new(&self.family)
                                    .id("bsb-font-family-select")
                                    .with_size(Size::Small)
                                    .h_full()
                                    .bg(rgb(RAISED))
                                    .border_color(rgb(palette::SURFACE_EDGE))
                                    .accessibility_label("Font family")
                                    .search_placeholder("Filter fonts…")
                                    .menu_max_h(unit(184.))
                                    .empty(|_, _| {
                                        div()
                                            .p(unit(8.))
                                            .text_color(rgb(palette::MUTED))
                                            .blue_text(TextRole::Body)
                                            .child("No matching fonts")
                                    }),
                            ),
                        ),
                    )
                    .child(
                        column("SIZE").w(unit(80.)).flex_none().child(
                            control("bsb-font-size").child(
                                NumberInput::new(&self.size)
                                    .with_size(Size::Small)
                                    .h_full()
                                    .bg(rgb(RAISED))
                                    .border_color(rgb(palette::SURFACE_EDGE))
                                    .stepper(false)
                                    .accessibility_label("Font size"),
                            ),
                        ),
                    )
                    .child(
                        column("STYLE").w(unit(100.)).flex_none().child(
                            control("bsb-font-style").child(
                                Select::new(&self.style)
                                    .id("bsb-font-style-select")
                                    .with_size(Size::Small)
                                    .h_full()
                                    .bg(rgb(RAISED))
                                    .border_color(rgb(palette::SURFACE_EDGE))
                                    .accessibility_label("Font style"),
                            ),
                        ),
                    ),
            )
            .child(
                column("PREVIEW").child(
                    div()
                        .debug_selector(|| "bsb-font-preview".into())
                        .h(unit(64.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .rounded(unit(4.))
                        .border_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .bg(rgb(RAISED))
                        .child(
                            div()
                                .flex_none()
                                .font_family(face)
                                .text_size(unit(preview_size))
                                .line_height(unit(preview_size * 1.25))
                                .when(style & 1 != 0, |el| el.font_weight(FontWeight::BOLD))
                                .when(style & 2 != 0, |el| el.italic())
                                .child("Aa Bb Cc 123"),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .pt(unit(12.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::MUTED))
                            .child(format!("{name} {size} {}", STYLES[style])),
                    )
                    .child(
                        footer_button("bsb-font-cancel", "Cancel")
                            .track_focus(&self.cancel_focus)
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .on_click(
                                cx.listener(|form, _, window, cx| form.finish(false, window, cx)),
                            ),
                    )
                    .child(
                        footer_button("bsb-font-ok", "OK")
                            .bg(rgb(palette::PRIMARY))
                            .text_color(rgb(palette::ON_PRIMARY))
                            .on_click(
                                cx.listener(|form, _, window, cx| form.finish(true, window, cx)),
                            ),
                    ),
            )
    }
}

fn column(label: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(unit(4.))
        .child(div().text_color(rgb(palette::MUTED)).child(label))
}

fn control(id: &'static str) -> Stateful<Div> {
    div().id(id).debug_selector(move || id.into()).h(unit(30.))
}

fn footer_button(id: &'static str, text: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .ghost()
        .compact()
        .flex_none()
        .h(unit(26.))
        .px(unit(12.))
        .py_0()
        .rounded(ButtonRounded::Small)
        .blue_text(TextRole::Body)
        .blue_label(text)
}

#[cfg(test)]
mod tests {
    use super::{families, font_size};
    use gpui_kit::component::select::SelectDelegate;

    #[test]
    fn installed_choices_keep_the_authored_missing_family_with_a_preview_fallback() {
        let (items, selected) = families(
            vec!["Verdana".into(), "Arial".into(), "Arial".into()],
            "Missing Blue Font",
        );
        assert_eq!(
            items
                .iter()
                .map(|item| item.name.as_ref())
                .collect::<Vec<&str>>(),
            ["Arial", "Missing Blue Font", "Roboto", "Verdana"]
        );
        let chosen = items.item(selected).unwrap();
        assert_eq!(chosen.name, "Missing Blue Font");
        assert_eq!(chosen.face, "Roboto");
    }

    #[test]
    fn a_case_variant_keeps_authored_spelling_and_resolves_the_installed_face() {
        let (items, selected) = families(vec!["Arial".into()], "arial");
        let chosen = items.item(selected).unwrap();
        assert_eq!(chosen.name, "arial");
        assert_eq!(chosen.face, "Arial");
    }

    #[test]
    fn size_preview_and_confirmation_use_the_same_rounding_and_bounds() {
        for (draft, expected) in [
            ("14", 14),
            ("14.5", 15),
            ("0", 1),
            ("300", 200),
            ("", 12),
            ("NaN", 12),
            ("inf", 12),
        ] {
            assert_eq!(font_size(draft), expected, "{draft}");
        }
    }
}
