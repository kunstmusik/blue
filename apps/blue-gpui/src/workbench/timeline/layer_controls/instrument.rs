//! The Track header's instrument control, following Electron's
//! TrackInstrumentControl: a library copy is dropped or pasted on it.
use super::{header::header_button, *};
use crate::workbench::library_transfer::{self, ProjectDrag, Transfer};
use blue_host::libraries::LibraryType;
use gpui_kit::{
    assets::IconName,
    component::{
        Icon,
        menu::{ContextMenuExt, PopupMenuItem},
    },
};

fn accepts(value: &Transfer, document: &str) -> bool {
    value.kind == LibraryType::Instrument && value.can_paste_into(document)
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
            self.commit_layer(
                scope,
                LayerEdit::SetInstrument {
                    xml: value.xml.clone(),
                },
                cx,
            );
        }
    }

    pub(super) fn instrument_control(
        &self,
        position: LayerPosition,
        layer: &TimelineLayer,
        scope: &LayerScope,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = match &layer.instrument {
            Some(name) => format!("Track Instrument: {name}"),
            None => "Track Instrument: None".into(),
        };
        let assigned = layer.instrument.is_some();
        let document = scope.document.clone();
        let accepted = move |data: &dyn std::any::Any, cx: &App| {
            library_transfer::drag_value(data, cx).is_some_and(|value| accepts(value, &document))
        };
        let (direct, project) = (accepted.clone(), accepted.clone());
        let (dropped, dragged) = (scope.clone(), scope.clone());
        let timeline = cx.weak_entity();
        let target = scope.clone();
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
                header_button("layer-instrument-button", width - 2.)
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
                    .on_click(|_, _, cx| cx.stop_propagation()),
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
            .context_menu(move |menu, _, cx| {
                let value =
                    library_transfer::current(cx).filter(|value| accepts(value, &target.document));
                let timeline = timeline.clone();
                let target = target.clone();
                menu.item(
                    PopupMenuItem::new("Paste")
                        .disabled(value.is_none())
                        .on_click(move |_, _, cx| {
                            if let Some(value) = &value {
                                let _ = timeline.update(cx, |this, cx| {
                                    this.assign_instrument(&target, value, cx);
                                });
                            }
                        }),
                )
            })
    }
}
