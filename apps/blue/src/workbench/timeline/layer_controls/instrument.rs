//! The Track header's instrument control, following Electron's
//! TrackInstrumentControl: its menu creates, edits, cuts, copies and pastes
//! the instrument, and a library copy can be dropped on it.
use super::{header::header_button, *};
use crate::workbench::{
    library_transfer::{self, ProjectDrag, Transfer},
    track_instrument::TrackInstrumentRequest,
};
use blue_data::project::TrackInstrumentKind;
use blue_host::libraries::LibraryType;
use gpui_kit::{
    assets::IconName,
    component::{Icon, menu::ContextMenuExt},
};

fn accepts(value: &Transfer, document: &str) -> bool {
    value.kind == LibraryType::Instrument && value.can_paste_into(document)
}

const NEW_INSTRUMENTS: [(&str, TrackInstrumentKind); 5] = [
    ("Generic Instrument", TrackInstrumentKind::Generic),
    ("Python Instrument", TrackInstrumentKind::Python),
    ("JavaScript Instrument", TrackInstrumentKind::JavaScript),
    ("BlueX7 Instrument", TrackInstrumentKind::BlueX7),
    (
        "BlueSynthBuilder Instrument",
        TrackInstrumentKind::BlueSynthBuilder,
    ),
];

/// Ask the Workbench, which commits unfinished fields before it builds the
/// command. A patch made here would be stale by then.
fn change_instrument(scope: &LayerScope, edit: LayerEdit, cx: &mut Context<Timeline>) {
    cx.emit(TrackInstrumentRequest::Change {
        document: scope.document.clone(),
        track: scope.target.to_opaque_id(),
        edit,
    });
}

fn highlight(style: StyleRefinement, accepted: bool) -> StyleRefinement {
    if accepted {
        style
            .bg(rgb(palette::PRIMARY).opacity(0.2))
            .border_color(rgb(palette::PRIMARY))
    } else {
        style
    }
}

impl Timeline {
    fn assign_instrument(&self, scope: &LayerScope, value: &Transfer, cx: &mut Context<Self>) {
        if accepts(value, &scope.document) && value.valid(cx) {
            let xml = value.xml.clone();
            change_instrument(scope, LayerEdit::SetInstrument { xml }, cx);
        }
    }

    pub(super) fn instrument_control(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        press: TrackPress,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let scope = &press.scope;
        let track = scope.target.to_opaque_id();
        // An unnamed instrument goes by its type.
        let shown = layer.instrument.as_ref().map(|name| {
            if !name.trim().is_empty() {
                return name.trim().to_owned();
            }
            self.project
                .read(cx)
                .document()
                .and_then(|document| document.track_instrument_target(&track))
                .map_or_else(String::new, |row| {
                    row.kind.rsplit('.').next().unwrap_or(row.kind).to_owned()
                })
        });
        let label = match &shown {
            Some(name) => format!("Track Instrument: {name}"),
            None => "Track Instrument: None".into(),
        };
        let edited = track.clone();
        let assigned = layer.instrument.is_some();
        let document = scope.document.clone();
        let accepted = move |data: &dyn std::any::Any, cx: &App| {
            library_transfer::drag_value(data, cx).is_some_and(|value| accepts(value, &document))
        };
        let (direct, project) = (accepted.clone(), accepted.clone());
        let (dropped, dragged) = (scope.clone(), scope.clone());
        let timeline = cx.weak_entity();
        let target = scope.clone();
        let project_editor = self.project.clone();
        div()
            .id("layer-instrument")
            .debug_selector(move || position.selector("instrument"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .mr(unit(2.))
            .w(unit(width))
            .h(unit(16.))
            .rounded(unit(3.))
            .border_1()
            .border_color(rgb(palette::BORDER).opacity(0.3))
            .when(assigned, |el| el.bg(rgb(palette::PRIMARY).opacity(0.2)))
            .child(
                // GPUI retains a pending mouse-down by element ID across redraws.
                // An edit must not deliver its release to the new revision's listener.
                header_button(("layer-instrument-button", scope.revision), width - 2.)
                    .h(unit(14.))
                    .accessibility_label(label.clone())
                    .tooltip(label)
                    .child(Icon::new(IconName::Music2).size(unit(12.)).text_color(rgb(
                        if assigned {
                            palette::FOREGROUND
                        } else {
                            palette::MUTED
                        },
                    )))
                    .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                        cx.stop_propagation();
                        if press.focus(this, w, cx) && assigned && event.click_count() == 2 {
                            cx.emit(TrackInstrumentRequest::Open(edited.clone()));
                        }
                    })),
            )
            .can_drop(move |data, _, cx| accepted(data, cx))
            .drag_over::<Transfer>(move |style, value, _, cx| highlight(style, direct(value, cx)))
            .drag_over::<ProjectDrag>(move |style, value, _, cx| {
                highlight(style, project(value, cx))
            })
            .on_drop(cx.listener(move |this, value: &Transfer, _, cx| {
                this.assign_instrument(&dropped, value, cx);
            }))
            .on_drop(cx.listener(move |this, drag: &ProjectDrag, _, cx| {
                if let Some(value) = drag.transfer() {
                    this.assign_instrument(&dragged, &value, cx);
                }
            }))
            .context_menu(move |menu, window, cx| {
                // Unapplied text or an open question allows no change.
                let ready = project_editor.read(cx).can_set_range(cx);
                let value =
                    library_transfer::current(cx).filter(|value| accepts(value, &target.document));
                let request = {
                    let timeline = timeline.clone();
                    let track = track.clone();
                    move |label: &'static str,
                          enabled: bool,
                          request: fn(String) -> TrackInstrumentRequest| {
                        let (timeline, track) = (timeline.clone(), track.clone());
                        crate::style::popup::item(label)
                            .disabled(!enabled)
                            .on_click(move |_, _, cx| {
                                let _ = timeline.update(cx, |_, cx| {
                                    cx.emit(request(track.clone()));
                                });
                            })
                    }
                };
                let paste = {
                    let (timeline, target) = (timeline.clone(), target.clone());
                    crate::style::popup::item("Paste")
                        .disabled(!ready || value.is_none())
                        .on_click(move |_, _, cx| {
                            if let Some(value) = &value {
                                let _ = timeline.update(cx, |this, cx| {
                                    this.assign_instrument(&target, value, cx);
                                });
                            }
                        })
                };
                let (timeline, target) = (timeline.clone(), target.clone());
                menu.label("Track Instrument")
                    .item(request(
                        "Edit Instrument",
                        assigned,
                        TrackInstrumentRequest::Open,
                    ))
                    .submenu(
                        "Use New Instrument",
                        window,
                        cx,
                        move |menu, popup_window, _| {
                            let menu = crate::menus::bounded_popup(menu, popup_window);
                            NEW_INSTRUMENTS
                                .into_iter()
                                .fold(menu, |menu, (label, kind)| {
                                    let (timeline, target) = (timeline.clone(), target.clone());
                                    let item = crate::style::popup::item(label).disabled(!ready);
                                    menu.item(item.on_click(move |_, _, cx| {
                                        let _ = timeline.update(cx, |_, cx| {
                                            let edit =
                                                LayerEdit::NewInstrument { instrument: kind };
                                            change_instrument(&target, edit, cx);
                                        });
                                    }))
                                })
                        },
                    )
                    .separator()
                    .item(request(
                        "Cut",
                        assigned && ready,
                        TrackInstrumentRequest::Cut,
                    ))
                    .item(request("Copy", assigned, TrackInstrumentRequest::Copy))
                    .item(paste)
            })
    }
}
