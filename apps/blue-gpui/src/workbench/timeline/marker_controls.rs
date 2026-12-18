//! Project snap controls and the marker row entry in the ruler menu.
use super::{markers::MarkerRevision, *};
use crate::style::{palette, unit};
use blue_data::project::MARKER_SNAP_VALUES;
use gpui_kit::component::{
    Icon, IconName,
    menu::{DropdownMenu, PopupMenuItem},
};

impl Timeline {
    pub(super) fn marker_controls(
        &self,
        state: &MarkerState,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let revision = MarkerRevision::new(state);
        let toggle = revision.clone();
        let enabled = state.snap_enabled;
        let value = state.snap_value;
        let visible = state.markers_visible;
        let timeline = cx.weak_entity();
        let ruler_timeline = timeline.clone();
        let ruler_revision = revision.clone();
        let color = if enabled {
            rgb(palette::FOREGROUND)
        } else {
            rgb(palette::MUTED)
        };
        let border = if enabled {
            rgba(palette::SELECTION_EDGE)
        } else {
            rgba(palette::DIVIDER)
        };
        let label = |text: String| {
            div()
                .text_size(unit(12.))
                .line_height(rems(1.))
                .font_weight(if cfg!(target_os = "macos") {
                    FontWeight::LIGHT
                } else {
                    FontWeight::NORMAL
                })
                .whitespace_nowrap()
                .child(text)
        };
        let button = |id| {
            Button::new(id)
                .ghost()
                .compact()
                .rounded_none()
                .h_full()
                .disabled(!editable)
        };
        let split = div()
            .flex()
            .items_center()
            .h(unit(22.))
            .rounded(unit(4.))
            .border_1()
            .border_color(border)
            .when(enabled, |el| el.bg(rgba(palette::SELECTION)))
            .child(
                div()
                    .debug_selector(|| "timeline-snap-toggle".into())
                    .h_full()
                    .child(
                        button("timeline-snap-toggle")
                            .toggled(enabled)
                            .px(unit(6.))
                            .child(
                                label(format!("Snap: {}", snap_label(value).1)).text_color(color),
                            )
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.commit_marker(
                                    &toggle,
                                    MarkerEdit::SetSnapEnabled { enabled: !enabled },
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "timeline-snap-menu".into())
                    .flex()
                    .items_center()
                    .h_full()
                    .border_l_1()
                    .border_color(border)
                    .child(
                        button("timeline-snap-menu")
                            .min_w_0()
                            .w(unit(20.))
                            .accessibility_label("Configure snap value")
                            .px(unit(4.))
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(unit(12.))
                                    .text_color(color),
                            )
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, w, cx| {
                                for label in ["Musical", "Triplets", "Time", "SMPTE", "Samples"] {
                                    let (timeline, revision) = (timeline.clone(), revision.clone());
                                    menu = menu.submenu(label, w, cx, move |mut menu, _, _| {
                                        for &choice in MARKER_SNAP_VALUES
                                            .iter()
                                            .filter(|v| snap_label(v).0 == label)
                                        {
                                            menu = menu.item(snap_item(
                                                choice,
                                                value,
                                                timeline.clone(),
                                                revision.clone(),
                                            ));
                                        }
                                        menu
                                    });
                                }
                                menu.separator().item(snap_item(
                                    "AUTO",
                                    value,
                                    timeline.clone(),
                                    revision.clone(),
                                ))
                            }),
                    ),
            );
        div()
            .flex()
            .flex_none()
            .items_center()
            .text_size(unit(12.))
            .gap(unit(6.))
            .child(split)
            .child(
                div()
                    .debug_selector(|| "timeline-ruler-menu".into())
                    .h(unit(22.))
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(
                        button("timeline-ruler-menu")
                            .px(unit(8.))
                            .child(label("Ruler".to_string()).text_color(rgb(palette::FOREGROUND)))
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                                let (timeline, revision) =
                                    (ruler_timeline.clone(), ruler_revision.clone());
                                menu.item(PopupMenuItem::new("Markers").checked(visible).on_click(
                                    move |_, _, cx| {
                                        _ = timeline.update(cx, |s, cx| {
                                            s.commit_marker(
                                                &revision,
                                                MarkerEdit::SetMarkersVisible { visible: !visible },
                                                cx,
                                            );
                                        });
                                    },
                                ))
                            }),
                    ),
            )
    }
}

fn snap_item(
    choice: &'static str,
    selected: &'static str,
    timeline: WeakEntity<Timeline>,
    revision: MarkerRevision,
) -> PopupMenuItem {
    PopupMenuItem::new(snap_label(choice).1)
        .checked(choice == selected)
        .on_click(move |_, _, cx| {
            _ = timeline.update(cx, |s, cx| {
                s.commit_marker(
                    &revision,
                    MarkerEdit::SetSnapValue {
                        value: choice.into(),
                    },
                    cx,
                );
            });
        })
}

fn snap_label(value: &str) -> (&'static str, &'static str) {
    match value {
        "BAR" => ("Musical", "Bar"),
        "HALF" => ("Musical", "1/2"),
        "EIGHTH" => ("Musical", "1/8"),
        "SIXTEENTH" => ("Musical", "1/16"),
        "THIRTY_SECOND" => ("Musical", "1/32"),
        "SIXTY_FOURTH" => ("Musical", "1/64"),
        "QUARTER_TRIPLET" => ("Triplets", "1/4T"),
        "EIGHTH_TRIPLET" => ("Triplets", "1/8T"),
        "SIXTEENTH_TRIPLET" => ("Triplets", "1/16T"),
        "ONE_SECOND" => ("Time", "1 sec"),
        "HUNDRED_MS" => ("Time", "100 ms"),
        "TEN_MS" => ("Time", "10 ms"),
        "ONE_MS" => ("Time", "1 ms"),
        "FRAME" => ("SMPTE", "Frame"),
        "SAMPLE" => ("Samples", "Sample"),
        "AUTO" => ("", "Auto"),
        _ => ("Musical", "Beat"),
    }
}
