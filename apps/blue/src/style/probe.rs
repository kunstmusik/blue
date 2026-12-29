//! Test-only observation immediately before the text child requests layout.
//! No extra layout node, no recording outside a scoped probe.
use super::{TextRole, unit};
use gpui_kit::{
    self as gpui, AnyElement, App, FontWeight, Hsla, IntoElement, Pixels, RenderOnce, SharedString,
    Window,
};
use std::cell::RefCell;

/// Read the current AccessKit tree after simulated accessibility activation.
/// Include the role because a form, its heading and an input can share a label.
pub(crate) fn named_nodes(
    view: &mut gpui::VisualTestContext,
    role: gpui::Role,
    label: &str,
) -> Vec<serde_json::Value> {
    let tree: serde_json::Value = view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
    });
    let role = format!("{role:?}");
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .filter(|aria| aria["role"] == role && aria["label"] == label)
        .cloned()
        .collect()
}

pub(crate) fn assert_heading(view: &mut gpui::VisualTestContext, title: &str) {
    let headings = named_nodes(view, gpui::Role::Heading, title);
    assert_eq!(headings.len(), 1, "expected one heading for {title}");
    assert_eq!(headings[0]["level"], 2);
}

#[derive(Debug, PartialEq)]
struct Metrics {
    size: Pixels,
    line: Pixels,
    snapped_line: Pixels,
    weight: FontWeight,
    family: SharedString,
    color: Hsla,
}

struct Visit {
    name: SharedString,
    rem: Pixels,
    scale: f32,
    metrics: Metrics,
}

thread_local! {
    static VISITS: RefCell<Option<Vec<Visit>>> = const { RefCell::new(None) };
}

#[derive(IntoElement)]
pub(super) struct Observed(pub(super) SharedString, pub(super) AnyElement);

impl RenderOnce for Observed {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        VISITS.with_borrow_mut(|visits| {
            if let Some(visits) = visits {
                let rem = window.rem_size();
                let text = window.text_style();
                let line = text.line_height.to_pixels(text.font_size, rem);
                visits.push(Visit {
                    name: self.0,
                    rem,
                    scale: window.scale_factor(),
                    metrics: Metrics {
                        size: text.font_size.to_pixels(rem),
                        line,
                        // GPUI text snaps to the display, while window.line_height()
                        // rounds to a whole logical pixel even at 2x.
                        snapped_line: window.pixel_snap(line),
                        weight: text.font_weight,
                        family: text.font_family,
                        color: text.color,
                    },
                });
            }
        });
        self.1
    }
}

pub(crate) struct Probe;

impl Probe {
    pub(crate) fn start() -> Self {
        VISITS.with_borrow_mut(|visits| {
            assert!(visits.is_none(), "a label probe is already active");
            *visits = Some(Vec::new());
        });
        Self
    }

    pub(crate) fn assert_label(&self, name: &str, role: TextRole, color: Hsla) {
        let weight = if role == TextRole::Headline {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        self.assert_weight(name, role, weight, color);
    }

    pub(crate) fn assert_weight(
        &self,
        name: &str,
        role: TextRole,
        weight: FontWeight,
        color: Hsla,
    ) {
        self.assert_font(name, role, weight, color, "Roboto".into());
    }
    pub(crate) fn assert_font(
        &self,
        name: &str,
        role: TextRole,
        weight: FontWeight,
        color: Hsla,
        family: SharedString,
    ) {
        VISITS.with_borrow(|visits| {
            let mut seen = false;
            for visit in visits
                .as_ref()
                .unwrap()
                .iter()
                .filter(|v| v.name.as_ref() == name)
            {
                seen = true;
                let line = unit(role.line_height()).to_pixels(visit.rem);
                let expected = Metrics {
                    size: unit(role.size()).to_pixels(visit.rem),
                    line,
                    // GPUI rounds half a device pixel toward zero.
                    snapped_line: gpui::px(
                        (f32::from(line) * visit.scale - 0.5).ceil() / visit.scale,
                    ),
                    weight,
                    family: family.clone(),
                    color,
                };
                assert_eq!(visit.metrics, expected, "{name}: {role:?}");
            }
            assert!(seen, "missing layout for {name}");
        });
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        VISITS.set(None);
    }
}

mod tests {
    use super::{Probe, VISITS};
    use crate::style::{BlueTypography, TextRole, measured, palette};
    use gpui_kit::{
        self as gpui, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
        div, px, rgb,
    };

    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .font_family("Roboto")
                .text_color(rgb(palette::MUTED))
                .blue_text(TextRole::Body)
                .child(
                    div()
                        .blue_text(TextRole::Headline)
                        .child(measured("heading")),
                )
                .child(div().blue_text(TextRole::Callout).child(measured("nested")))
                .child(
                    div()
                        .blue_text(TextRole::Subheadline)
                        .child(measured("tick")),
                )
        }
    }

    #[gpui::test]
    #[should_panic(expected = "nested: Body")]
    fn rendered_probe_rejects_a_nested_override_even_when_the_parent_matches(
        cx: &mut TestAppContext,
    ) {
        let probe = Probe::start();
        let (_, view) = cx.add_window_view(|_, _| Sample);
        view.update(|window, cx| window.draw(cx).clear(cx));
        probe.assert_label("nested", TextRole::Body, rgb(palette::MUTED).into());
    }

    #[gpui::test]
    fn rendered_roles_scale_together_and_only_headline_requires_bold(cx: &mut TestAppContext) {
        let (_, view) = cx.add_window_view(|_, _| Sample);
        let muted = rgb(palette::MUTED).into();
        for scale in [1., 2.] {
            for rem in [8., 16., 32., 48.] {
                let probe = Probe::start();
                view.update(|window, cx| {
                    window.set_scale_factor(scale);
                    window.set_rem_size(px(rem));
                    window.draw(cx).clear(cx);
                });
                VISITS.with_borrow(|visits| {
                    assert!(
                        visits
                            .as_ref()
                            .unwrap()
                            .iter()
                            .all(|v| v.rem == px(rem) && v.scale == scale)
                    );
                });
                probe.assert_label("heading", TextRole::Headline, muted);
                probe.assert_label("nested", TextRole::Callout, muted);
                probe.assert_label("tick", TextRole::Subheadline, muted);
            }
        }
    }
}
