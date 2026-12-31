//! Project snap controls and the marker row entry in the ruler menu.
use super::{markers::MarkerRevision, timing::TimingMap, *};
use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::workbench::snap::snap_label;
use blue_data::project::{MARKER_SNAP_VALUES, ScoreTimingEdit};
use gpui_kit::component::{
    Icon, IconName,
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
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
        let project = self.project.clone();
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
                .blue_text(TextRole::Callout)
                .font_weight(FontWeight::NORMAL)
                .whitespace_nowrap()
                .child(text)
        };
        let button = |id| {
            Button::new(id)
                .ghost()
                .compact()
                .rounded_none()
                .h_full()
                .tab_stop(editable)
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
                div().h_full().child(
                    button("timeline-snap-toggle")
                        .debug_selector(|| "timeline-snap-toggle".into())
                        .accessibility_label(format!("Snap: {}", snap_label(value).1))
                        .toggled(enabled)
                        .px(unit(6.))
                        .child(label(format!("Snap: {}", snap_label(value).1)).text_color(color))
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
                    .flex()
                    .items_center()
                    .h_full()
                    .border_l_1()
                    .border_color(border)
                    .child(
                        button("timeline-snap-menu")
                            .debug_selector(|| "timeline-snap-menu".into())
                            .min_w_0()
                            .w(unit(20.))
                            .accessibility_label("Configure snap value")
                            .px(unit(4.))
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(unit(12.))
                                    .text_color(color),
                            )
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, w, cx| {
                                let mut menu = crate::menus::bounded_popup(menu, w);
                                for label in ["Musical", "Triplets", "Time", "SMPTE", "Samples"] {
                                    let (timeline, revision) = (timeline.clone(), revision.clone());
                                    menu =
                                        menu.submenu(label, w, cx, move |menu, popup_window, _| {
                                            let mut menu =
                                                crate::menus::bounded_popup(menu, popup_window);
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
            .blue_text(TextRole::Callout)
            .gap(unit(6.))
            .child(split)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(unit(22.))
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(
                        button("timeline-ruler-menu")
                            .debug_selector(|| "timeline-ruler-menu".into())
                            .accessibility_label("Ruler")
                            .px(unit(8.))
                            .child(label("Ruler".to_string()).text_color(rgb(palette::FOREGROUND)))
                            .dropdown_menu_with_anchor(
                                Anchor::TopRight,
                                move |menu, window, cx| {
                                    let menu = crate::menus::bounded_popup(menu, window);
                                    let (timeline, revision) =
                                        (ruler_timeline.clone(), ruler_revision.clone());
                                    let menu = menu.item(
                                        popup::item("Markers").checked(visible).on_click(
                                            move |_, _, cx| {
                                                _ = timeline.update(cx, |s, cx| {
                                                    s.commit_marker(
                                                        &revision,
                                                        MarkerEdit::SetMarkersVisible {
                                                            visible: !visible,
                                                        },
                                                        cx,
                                                    );
                                                });
                                            },
                                        ),
                                    );
                                    timing_items(menu, &project, &ruler_timeline, window, cx)
                                },
                            ),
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
    popup::item(snap_label(choice).1)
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

fn timing_items(
    mut menu: PopupMenu,
    project: &Entity<ProjectEditor>,
    timeline: &WeakEntity<Timeline>,
    window: &Window,
    cx: &App,
) -> PopupMenu {
    let preview = project.read(cx);
    let (Some(root), Some(revision)) = (
        crate::window_content_id(window, cx),
        preview.transport().map(|view| view.patch.clone()),
    ) else {
        return menu;
    };
    let host = window.window_handle();
    let Some(document) = preview.history().map(|history| history.document()) else {
        return menu;
    };
    let Ok(timing) = document.score_timing() else {
        return menu;
    };
    for (label, visible, edit) in [
        (
            "Show Tempo Row",
            timing.tempo_row_visible,
            ScoreTimingEdit::SetTempoRowVisible {
                visible: !timing.tempo_row_visible,
            },
        ),
        (
            "Show Meter Row",
            timing.meter_visible,
            ScoreTimingEdit::SetMeterVisible {
                visible: !timing.meter_visible,
            },
        ),
    ] {
        let patch = document.score_timing_patch(edit);
        let timeline = timeline.clone();
        menu = menu.item(
            popup::item(label)
                .checked(visible)
                .on_click(move |_, window, cx| {
                    if window.window_handle() != host
                        || crate::window_content_id(window, cx) != Some(root)
                    {
                        return;
                    }
                    let _ = timeline.update(cx, |timeline, cx| {
                        timeline.submit_timing_request(patch.clone(), window, cx);
                    });
                }),
        );
    }
    for (selector, label, map) in [
        ("timeline-configure-ruler", "Ruler Configuration…", None),
        (
            "timeline-edit-tempo-map",
            "Edit Tempo Map…",
            Some(TimingMap::Tempo),
        ),
        (
            "timeline-edit-meter-map",
            "Edit Time Signature Map…",
            Some(TimingMap::Meter),
        ),
    ] {
        let timeline = timeline.clone();
        let revision = revision.clone();
        menu = menu.item(
            popup::identified(label, selector).on_click(move |_, window, cx| {
                let timeline = timeline.clone();
                let revision = revision.clone();
                window.defer(cx, move |window, cx| {
                    if window.window_handle() != host
                        || crate::window_content_id(window, cx) != Some(root)
                    {
                        return;
                    }
                    let _ = timeline.update(cx, |timeline, cx| {
                        if timeline
                            .project
                            .read(cx)
                            .transport()
                            .is_some_and(|view| view.patch == revision)
                        {
                            if let Some(map) = map {
                                timeline.show_timing_map(map, window, cx);
                            } else {
                                timeline.show_ruler_settings(window, cx);
                            }
                        }
                    });
                });
            }),
        );
    }
    menu = menu.separator();
    for (label, increase) in [("Zoom Score In", true), ("Zoom Score Out", false)] {
        let timeline = timeline.clone();
        let revision = revision.clone();
        menu = menu.item(popup::item(label).on_click(move |_, window, cx| {
            if window.window_handle() != host || crate::window_content_id(window, cx) != Some(root)
            {
                return;
            }
            let _ = timeline.update(cx, |timeline, cx| {
                if timeline.path.is_empty()
                    && timeline
                        .project
                        .read(cx)
                        .transport()
                        .is_some_and(|view| view.patch == revision)
                {
                    timeline.zoom_at(increase, timeline.scroll.bounds().left(), window, cx);
                }
            });
        }));
    }
    menu
}

#[cfg(test)]
mod toolbar_tests;
