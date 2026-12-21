//! Score selection commands share the popup's captured revision and owner.
//! A Shift dialog owns only its text until the same selection can commit.
use super::*;
use blue_data::project::{SelectionEdit, SelectionTransform};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::{DialogEntrance, DialogId},
    input::{Input, InputEvent, InputState},
};
use std::collections::HashSet;

pub(super) struct SelectionMenu {
    targets: Vec<String>,
    poly_layer: Option<String>,
    minimum: f64,
}

impl Timeline {
    pub(super) fn selection_transforms(
        &self,
        targets: &[String],
        poly_layer: Option<String>,
    ) -> Option<SelectionMenu> {
        let unique: HashSet<_> = targets.iter().map(String::as_str).collect();
        if unique.is_empty() || unique.len() != targets.len() {
            return None;
        }

        // At Score root, rows across all editable groups share a surface.
        // Inside a PolyObject, sections() exposes just that object's layers.
        let mut found = 0;
        let mut minimum = f64::INFINITY;
        for section in self.sections().into_iter().filter(|s| s.placement_enabled) {
            for layer in section
                .layers
                .iter()
                .filter(|layer| layer.accepts_new_phrase)
            {
                for object in &layer.objects {
                    if object
                        .target
                        .as_deref()
                        .is_some_and(|id| unique.contains(id))
                    {
                        minimum = minimum.min(object.start_beat);
                        found += 1;
                    }
                }
            }
        }
        (found == unique.len() && minimum.is_finite()).then(|| SelectionMenu {
            targets: targets.to_vec(),
            poly_layer,
            minimum,
        })
    }

    fn selection_choice(
        &mut self,
        owner: &SelectionOwner,
        op: SelectionEdit,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        if let Some(history) = self.project.read(cx).history() {
            let patch = history.document().selection_patch(op);
            self.structure_generation += 1;
            cx.emit(ProjectOperation::Selection(patch));
        }
    }

    fn begin_selection_shift(
        &mut self,
        owner: &SelectionOwner,
        targets: Vec<String>,
        minimum: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !owner.matches(self, window, cx) {
            return;
        }
        // The menu's ordinary dismissal must not invalidate the dialog that
        // replaced it. Retire only our menu subscription; Kit closes the popup.
        drop(self.structure_popup.take());
        self.structure_generation += 1;
        let mut owner = owner.clone();
        owner.generation = self.structure_generation;
        let host = window.window_handle();
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                let Some(view) = owner.timeline.upgrade() else {
                    return;
                };
                let timeline = view.read(cx);
                if owner.matches(timeline, window, cx) {
                    window.focus(&timeline.surface_focus(), cx);
                    ShiftDraft::open(owner, targets, minimum, window, cx);
                }
            });
        });
        cx.notify();
    }
}

impl SelectionMenu {
    pub(super) fn items(
        self,
        menu: PopupMenu,
        timeline: &WeakEntity<Timeline>,
        scope: &StructureScope,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(host) = timeline.upgrade() else {
            return menu;
        };
        let owner = SelectionOwner {
            editor_revision: host.read(cx).project.read(cx).editor_revision(),
            timeline: timeline.clone(),
            scope: scope.clone(),
            generation,
        };
        let mut menu = menu.separator();
        if let Some(layer) = self.poly_layer {
            menu = menu.item(owner.item(
                "Convert to PolyObject",
                "score-convert-polyobject",
                SelectionEdit::ConvertToPolyObject {
                    targets: self.targets.clone(),
                    layer,
                },
            ));
        }
        if self.targets.len() > 1 {
            let transform = |op| SelectionEdit::Transform {
                targets: self.targets.clone(),
                transform: op,
            };
            menu = menu
                .item(owner.item(
                    "Follow the Leader",
                    "score-follow-leader",
                    transform(SelectionTransform::FollowTheLeader),
                ))
                .item(owner.item(
                    "Reverse",
                    "score-reverse",
                    transform(SelectionTransform::Reverse),
                ))
                .submenu("Align", window, cx, {
                    let owner = owner.clone();
                    let targets = self.targets.clone();
                    move |menu, _, _| {
                        [
                            (
                                "Align Left",
                                "score-align-left",
                                SelectionTransform::AlignLeft,
                            ),
                            (
                                "Align Center",
                                "score-align-center",
                                SelectionTransform::AlignCenter,
                            ),
                            (
                                "Align Right",
                                "score-align-right",
                                SelectionTransform::AlignRight,
                            ),
                        ]
                        .into_iter()
                        .fold(
                            menu,
                            |menu, (label, selector, transform)| {
                                menu.item(owner.item(
                                    label,
                                    selector,
                                    SelectionEdit::Transform {
                                        targets: targets.clone(),
                                        transform,
                                    },
                                ))
                            },
                        )
                    }
                });
        }

        menu.item(
            PopupMenuItem::element(|_, _| {
                div()
                    .debug_selector(|| "score-shift".into())
                    .child("Shift…")
            })
            .accessibility_label("Shift…")
            .on_click(move |_, window, cx| {
                _ = owner.timeline.update(cx, |timeline, cx| {
                    timeline.begin_selection_shift(
                        &owner,
                        self.targets.clone(),
                        self.minimum,
                        window,
                        cx,
                    );
                });
            }),
        )
    }
}

#[derive(Clone)]
struct SelectionOwner {
    editor_revision: u64,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
}

impl SelectionOwner {
    fn matches(&self, timeline: &Timeline, window: &Window, cx: &App) -> bool {
        window.is_window_active()
            && timeline.structure_generation == self.generation
            && timeline.project.read(cx).editor_revision() == self.editor_revision
            && timeline.structure_current(&self.scope, window, cx)
            && !timeline.inline_draft_blocked(cx)
            && timeline
                .owner
                .upgrade()
                .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
    }

    fn item(
        &self,
        label: &'static str,
        selector: &'static str,
        op: SelectionEdit,
    ) -> PopupMenuItem {
        let owner = self.clone();
        PopupMenuItem::element(move |_, _| {
            div().debug_selector(move || selector.into()).child(label)
        })
        .accessibility_label(label)
        .on_click(move |_, window, cx| {
            _ = owner.timeline.update(cx, |timeline, cx| {
                timeline.selection_choice(&owner, op.clone(), window, cx);
            });
        })
    }
}

struct ShiftDraft {
    owner: SelectionOwner,
    targets: Vec<String>,
    minimum: f64,
    input: Entity<InputState>,
    dialog: Option<DialogId>,
    error: Option<&'static str>,
    _input_events: Subscription,
}

impl ShiftDraft {
    fn open(
        owner: SelectionOwner,
        targets: Vec<String>,
        minimum: f64,
        window: &mut Window,
        cx: &mut App,
    ) {
        let form = cx.new(|cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
            let input_events =
                cx.subscribe_in(&input, window, |form, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => form.finish(true, window, cx),
                    InputEvent::Change if form.error.take().is_some() => cx.notify(),
                    _ => {}
                });
            Self {
                owner,
                targets,
                minimum,
                input,
                dialog: None,
                error: None,
                _input_events: input_events,
            }
        });

        let content = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let confirm = content.downgrade();
            let cancel = confirm.clone();
            dialog
                .title("Shift Selected Objects")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(320.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .overlay_closable(false)
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    _ = confirm.update(cx, |form, cx| form.finish(true, window, cx));
                    false
                })
                .on_cancel(move |_, window, cx| {
                    _ = cancel.update(cx, |form, cx| form.finish(false, window, cx));
                    false
                })
                .child(content.clone())
        });
        form.update(cx, |form, cx| {
            form.dialog = Some(id);
            form.input.update(cx, |state, cx| {
                state.focus(window, cx);
                state.select_all(window, cx);
            });
        });
    }

    fn finish(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() || self.input.read(cx).is_composing() {
            return;
        }
        let current = self
            .owner
            .timeline
            .upgrade()
            .is_some_and(|timeline| self.owner.matches(timeline.read(cx), window, cx));
        let edit = if accept && current {
            match parse_shift(self.input.read(cx).value().as_ref(), self.minimum) {
                Ok(beats) => Some(SelectionEdit::Transform {
                    targets: self.targets.clone(),
                    transform: SelectionTransform::Shift { beats },
                }),
                Err(message) => {
                    self.error = Some(message);
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(edit) = edit {
            _ = self.owner.timeline.update(cx, |timeline, cx| {
                timeline.selection_choice(&self.owner, edit, window, cx);
            });
        }
    }
}

fn parse_shift(input: &str, minimum: f64) -> Result<f64, &'static str> {
    let amount = input
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or("Shift must be a valid number of beats.")?;
    if minimum + amount < 0. {
        return Err("Shift would move an object before beat 0.");
    }
    Ok(amount)
}

impl Render for ShiftDraft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().flex_none().child("Shift by beats"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "score-shift-beats".into())
                            .child(Input::new(&self.input).aria_label("Shift by beats")),
                    ),
            )
            .when_some(self.error, |dialog, error| {
                dialog.child(
                    div()
                        .debug_selector(|| "score-shift-error".into())
                        .text_color(rgb(palette::DANGER))
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        Button::new("score-shift-cancel")
                            .label("Cancel")
                            .debug_selector(|| "score-shift-cancel".into())
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(false, window, cx)),
                            ),
                    )
                    .child(
                        Button::new("score-shift-ok")
                            .primary()
                            .label("OK")
                            .debug_selector(|| "score-shift-ok".into())
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(true, window, cx)),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests;
