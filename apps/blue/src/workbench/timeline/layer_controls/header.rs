//! Timeline header presentation and button dispatch.
use super::*;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::LayerMuteSoloAuthority;
use gpui_kit::component::{
    Icon, IconName, button::ButtonCustomVariant, input::Input, popover::Popover,
};

#[derive(Clone, Copy)]
pub(in crate::workbench::timeline) struct LayerPosition(
    pub(in crate::workbench::timeline) usize,
    pub(in crate::workbench::timeline) usize,
);

impl LayerPosition {
    pub(super) fn selector(self, control: &str) -> String {
        format!("timeline-{control}-{}-{}", self.0, self.1)
    }
}

pub(in crate::workbench::timeline) struct LayerHeader {
    pub(in crate::workbench::timeline) position: LayerPosition,
    pub(in crate::workbench::timeline) context: SectionKind,
    pub(in crate::workbench::timeline) minimum: u64,
    pub(in crate::workbench::timeline) height: f32,
    pub(in crate::workbench::timeline) track_press: Option<TrackPress>,
}

struct LayerControls<'a> {
    position: LayerPosition,
    layer: &'a TimelineLayer,
    name: &'a str,
    scope: Option<&'a LayerScope>,
    compact: bool,
    rem: Pixels,
}

pub(super) fn header_button(id: impl Into<ElementId>, width: f32) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .min_w_0()
        .w(unit(width))
        .h(unit(16.))
        .p_0()
        .rounded(px(0.))
}

/// Non-latching header actions use the same quiet outline and label as
/// inactive M/S. A populated chain is marked in the label, not as focus.
pub(in crate::workbench::timeline) fn header_action(
    id: impl Into<ElementId>,
    width: f32,
    mark: &'static str,
    color: u32,
    cx: &App,
) -> Button {
    header_button(id, width)
        .custom(
            ButtonCustomVariant::new(cx)
                .hover(rgb(palette::HOVER).into())
                .active(rgb(palette::BUTTON_ACTIVE).into()),
        )
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(palette::BORDER).opacity(0.3))
        .child(
            div()
                .blue_text(TextRole::Callout)
                .font_weight(FontWeight::NORMAL)
                .text_color(rgb(color))
                .child(crate::style::measured(mark)),
        )
}

impl Timeline {
    pub(in crate::workbench::timeline) fn layer_header(
        &self,
        header: LayerHeader,
        layer: &TimelineLayer,
        paint: &ScorePaint<'_>,
        cx: &Context<Self>,
    ) -> Div {
        let ScorePaint { axis, rem, .. } = *paint;
        let LayerHeader {
            position,
            context,
            minimum,
            height,
            track_press,
        } = header;
        let scope = self.scope_for_layer(layer, cx);
        let name = if layer.name.is_empty() {
            format!("Layer {}", position.1 + 1)
        } else {
            layer.name.clone()
        };
        // A minimum-height row has room for one line. Page the controls instead
        // of clipping them or stealing space from the lane below.
        let compact = axis.header < crate::style::rem_value(160.);
        let paged = compact && context != SectionKind::Patterns;
        let more = paged && self.layer_more.as_ref() == Some(&layer.key);
        let controls = LayerControls {
            position,
            layer,
            name: &name,
            scope: scope.as_ref(),
            compact,
            rem,
        };
        let inline = self
            .draft_input(layer, DraftKind::Name)
            .map(|input| (input, "Layer name"))
            .or_else(|| {
                self.draft_input(layer, DraftKind::Height)
                    .map(|input| (input, "Layer height in pixels"))
            });
        let selected = self.layer_selection.contains(&layer.key);
        let focused = self.layer_selection.focused(&layer.key);
        let select = || {
            let press = track_press.clone();
            let target = self.layer_identity(layer, cx);
            let timeline = cx.weak_entity();
            move |e: &MouseDownEvent, w: &mut Window, cx: &mut App| {
                if e.click_count != 1 {
                    return;
                }
                let Some(mut target) = target.clone() else {
                    return;
                };
                w.prevent_default();
                cx.stop_propagation();
                // Do not blur a rejected entry or consume a successful press
                // merely because settling the previous field changed revision.
                let Some(entity) = timeline.upgrade() else {
                    return;
                };
                if !entity.read(cx).header_draft_valid(cx) {
                    return;
                }
                let Some(revision) = Timeline::prepare_press(
                    &timeline,
                    PressTarget::LayerControl,
                    &target.document,
                    target.revision,
                    w,
                    cx,
                ) else {
                    return;
                };
                target.revision = revision;
                entity.update(cx, |s, cx| {
                    if s.layer_in_scope(&target, cx).is_some() && s.prepare_layer_input(w, cx) {
                        // Only this press may follow the revision from settling
                        // a previous field. Route and select the same current key.
                        if let Some(mut press) = press.clone() {
                            press.scope.revision = revision;
                            if !press.focus(s, w, cx) {
                                return;
                            }
                        }
                        s.select_layer(&target.target, e.modifiers.shift);
                        w.focus(&s.layer_focus, cx);
                        cx.notify();
                    }
                });
            }
        };
        let name_label = div()
            .id("layer-name")
            .debug_selector(move || position.selector("layer-name"))
            .h(unit(19.))
            .flex_1()
            .min_w_0()
            .blue_text(TextRole::Body)
            .font_weight(FontWeight::NORMAL)
            .text_color(rgb(palette::LAYER_TEXT))
            .when_some(inline, |el, (input, label)| {
                // Inline presses focus MIDI but do not select the layer.
                el.when_some(track_press.clone(), |el, press| press.capture(el, cx))
                    .child(
                        Input::new(input)
                            .h(unit(18.))
                            .appearance(false)
                            .aria_label(label)
                            .blue_text(TextRole::Body),
                    )
            })
            .when(inline.is_none(), |el| {
                el.on_mouse_down(MouseButton::Left, select())
                    .child(div().truncate().child(crate::style::measured(name.clone())))
                    .when(layer.audio_clip_count > 0, |el| {
                        let clips = format!("Audio clips: {}", layer.audio_clip_count);
                        el.tooltip(move |window, cx| {
                            crate::style::hint(clips.clone()).build(window, cx)
                        })
                    })
                    .when_some(scope.clone(), |el, target| {
                        let key_target = target.clone();
                        let double_press = track_press.clone();
                        el.tab_index(0)
                            .aria_label(format!("Layer name: {name}"))
                            .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                                if e.keystroke.key == "enter" {
                                    cx.stop_propagation();
                                    s.start_layer_draft(&key_target, DraftKind::Name, w, cx);
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                    if e.click_count == 2 {
                                        w.prevent_default();
                                        cx.stop_propagation();
                                        if double_press
                                            .as_ref()
                                            .is_none_or(|press| press.focus(s, w, cx))
                                        {
                                            s.start_layer_draft(&target, DraftKind::Name, w, cx);
                                        }
                                    }
                                }),
                            )
                    })
            });
        let panel = div()
            .id("layer-header")
            .relative()
            .flex()
            .flex_col()
            .h_full()
            .flex_1()
            .min_w_0()
            .bg(rgb(palette::SURFACE))
            .on_mouse_down(MouseButton::Left, select())
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(rgba(palette::SELECTION))
                        .border_l_2()
                        .when(focused, |edge| edge.border_1().border_l_2())
                        .border_color(rgb(palette::FOCUS)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    // Only the name and free header space select. Child buttons
                    // and the inline editor own their presses.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(!more, |el| {
                        el.gap(unit(1.))
                            .pl(unit(if compact { 3. } else { 8. }))
                            .pr(unit(if compact { 2. } else { 4. }))
                            .child(name_label)
                    })
                    .pt(unit(2.))
                    .when(!paged || more, |el| {
                        el.when_some(
                            // Stays while text is unapplied. Its menu says what can run.
                            track_press,
                            |el, press| {
                                let width = if compact { 14. } else { 20. };
                                el.child(self.instrument_control(position, layer, press, width, cx))
                            },
                        )
                        .child(self.layer_color(&controls, cx))
                    })
                    .when(!more, |el| {
                        el.children([
                            self.layer_toggle(&controls, LayerToggle::Mute, cx),
                            self.layer_toggle(&controls, LayerToggle::Solo, cx),
                        ])
                    })
                    .when((!paged || more) && context != SectionKind::Patterns, |el| {
                        el.child(self.layer_processor_control(layer, scope.is_some(), compact, cx))
                            .children(self.automation_button(
                                position,
                                layer,
                                scope.as_ref(),
                                compact,
                                cx,
                            ))
                    })
                    .when(paged, |el| {
                        // At 80 points the secondary page fits Track (16), color
                        // (14), processors (20), automation (16) and return (14).
                        let key = layer.key.clone();
                        let (label, icon) = if more {
                            ("Show layer name, mute and solo", IconName::ChevronLeft)
                        } else {
                            ("More layer controls", IconName::ChevronRight)
                        };
                        el.when(more, |el| el.child(div().flex_1().min_w_0()))
                            .child(
                                header_button("layer-more", 14.)
                                    .debug_selector(move || position.selector("more"))
                                    .accessibility_label(label)
                                    .tooltip(label)
                                    .child(Icon::new(icon).size(unit(12.)))
                                    .on_click(cx.listener(move |timeline, _, window, cx| {
                                        cx.stop_propagation();
                                        if timeline.prepare_layer_input(window, cx) {
                                            timeline.layer_more = (!more).then(|| key.clone());
                                            cx.notify();
                                        }
                                    })),
                            )
                    }),
            )
            .when(
                context != SectionKind::Patterns && height >= crate::style::rem_value(44.),
                |el| {
                    el.children(
                        self.automation_line(position, layer, scope.as_ref(), cx)
                            .map(|line| {
                                line.on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation()
                                })
                            }),
                    )
                },
            );
        let panel = if let Some(scope) = scope.filter(|_| layer.default_height.is_some()) {
            let grip = self.layer_resize_handle(
                position,
                ResizeEdge::new(layer.height, minimum),
                &scope,
                axis,
                cx,
            );
            panel.child(grip)
        } else {
            panel
        };
        let panel = if let Some(scope) = self.header_scope(paint, cx) {
            self.structure_menu(panel, &scope, StructureMenu::Header(layer.key.clone()), cx)
        } else {
            panel.into_any_element()
        };
        div()
            .flex()
            .w_full()
            .h_full()
            .bg(rgb(palette::LAYER_HEADER))
            .child(panel)
    }

    pub(in crate::workbench) fn header_draft_valid(&self, cx: &App) -> bool {
        let Some(LayerActivity {
            mode: LayerMode::Draft { kind, input, .. },
            ..
        }) = &self.layer_activity
        else {
            return true;
        };
        let input = input.read(cx);
        if input.is_composing() {
            return false;
        }
        let value = input.value();
        match kind {
            DraftKind::Height => parse_height(&value).is_some(),
            DraftKind::Name => !value.trim().is_empty(),
            DraftKind::Color => true,
        }
    }

    fn layer_toggle(
        &self,
        controls: &LayerControls<'_>,
        toggle: LayerToggle,
        cx: &Context<Self>,
    ) -> Div {
        let LayerControls {
            position,
            layer,
            name,
            scope,
            compact,
            ..
        } = *controls;
        let width = if compact { 18. } else { 20. };
        let (id, mark, active, action, active_bg, active_text, edit) = match toggle {
            LayerToggle::Mute => (
                "mute",
                "M",
                layer.muted,
                if layer.muted { "Unmute" } else { "Mute" },
                palette::LAYER_MUTE,
                palette::LAYER_MUTE_TEXT,
                LayerEdit::SetMuted {
                    muted: !layer.muted,
                },
            ),
            LayerToggle::Solo => (
                "solo",
                "S",
                layer.solo,
                if layer.solo { "Unsolo" } else { "Solo" },
                palette::LAYER_SOLO,
                palette::LAYER_SOLO_TEXT,
                LayerEdit::SetSolo { solo: !layer.solo },
            ),
        };
        let audio = layer.mute_solo_authority;
        let label = match audio {
            LayerMuteSoloAuthority::Event => format!("{action} layer {name}"),
            LayerMuteSoloAuthority::Audio => format!("{action} mixer channel for {name}"),
            LayerMuteSoloAuthority::UnlinkedAudio => format!("No mixer channel for {name}"),
        };
        let timeline = cx.weak_entity();
        let target = scope.cloned().or_else(|| {
            self.layer_identity(layer, cx)
                .filter(|_| self.project.read(cx).can_prepare_edit())
        });
        let enabled = target.is_some() && !matches!(audio, LayerMuteSoloAuthority::UnlinkedAudio);
        div()
            .debug_selector(move || position.selector(id))
            .flex_none()
            .rounded(unit(3.))
            .when(active, |el| el.bg(rgb(active_bg)))
            .when(!active, |el| {
                el.border_1()
                    .border_color(rgb(palette::BORDER).opacity(0.3))
            })
            .w(unit(width))
            .h(unit(16.))
            .child(
                header_button(id, if active { width } else { width - 2. })
                    // Kit's ghost press would cover the active fill under its dark glyph.
                    .custom(if active {
                        ButtonCustomVariant::new(cx)
                            .hover(rgba(palette::LAYER_TOGGLE_HOVER).into())
                            .active(rgba(palette::LAYER_TOGGLE_PRESSED).into())
                    } else {
                        ButtonCustomVariant::new(cx)
                            .hover(rgb(palette::HOVER).into())
                            .active(rgb(palette::BUTTON_ACTIVE).into())
                    })
                    .h(unit(if active { 16. } else { 14. }))
                    .disabled(!enabled)
                    .toggled(active)
                    .accessibility_label(label.clone())
                    .tooltip(label)
                    .child(
                        div()
                            .blue_text(TextRole::Callout)
                            .font_weight(FontWeight::NORMAL)
                            .text_color(rgb(if active {
                                active_text
                            } else {
                                palette::LAYER_DETAIL
                            }))
                            .child(crate::style::measured(mark)),
                    )
                    .on_click(move |_, w, cx| {
                        cx.stop_propagation();
                        let Some(mut target) = target.clone() else {
                            return;
                        };
                        let Some(revision) = Timeline::prepare_press(
                            &timeline,
                            PressTarget::LayerControl,
                            &target.document,
                            target.revision,
                            w,
                            cx,
                        ) else {
                            return;
                        };
                        target.revision = revision;
                        let _ = timeline.update(cx, |s, cx| {
                            if s.prepare_layer_input(w, cx) {
                                s.commit_layer(&target, edit.clone(), cx);
                            }
                        });
                    }),
            )
    }

    fn layer_color(&self, controls: &LayerControls<'_>, cx: &Context<Self>) -> Div {
        let LayerControls {
            position,
            layer,
            name,
            scope,
            compact,
            rem,
        } = *controls;
        let width = if compact { 14. } else { 16. };
        let color = display_color(layer);
        let picker = self.color_picker(&layer.key).cloned();
        let trigger = header_button("layer-color", width - 2.)
            .h(unit(14.))
            .bg(rgb(color))
            .custom(
                ButtonCustomVariant::new(cx)
                    .hover(rgb(color).into())
                    .active(rgb(color).into()),
            )
            .accessibility_label(format!("Layer color for {name}"))
            .tooltip(format!("Layer color: {name} · #{color:06x}"))
            .disabled(scope.is_none());
        let timeline = cx.weak_entity();
        let target = scope.cloned();
        let popover = Popover::new("layer-color-picker")
            .open(picker.is_some())
            .p_0()
            .anchor(Anchor::TopCenter)
            .offset(rem * crate::style::rem_value(8.))
            .on_open_change(move |open, window, cx| {
                let Some(target) = &target else { return };
                let _ = timeline.update(cx, |s, cx| {
                    if *open {
                        s.start_layer_draft(target, DraftKind::Color, window, cx);
                        return;
                    }
                    s.invalidate_layer_activity(window, cx);
                    if s.layer_activity.as_ref().is_some_and(|g| {
                        g.scope == *target
                            && matches!(
                                g.mode,
                                LayerMode::Draft {
                                    kind: DraftKind::Color,
                                    ..
                                }
                            )
                    }) {
                        let patch = s.layer_draft_patch(cx);
                        s.finish_layer_activity(window, cx);
                        if let Some(patch) = patch {
                            cx.emit(ProjectOperation::Layer(patch));
                        }
                    }
                });
            })
            .trigger(trigger)
            .content(move |_, _, _| div().children(picker.clone()));
        div()
            .debug_selector(move || position.selector("color"))
            .flex_none()
            .when(!compact, |el| el.mr(unit(2.)))
            .rounded(unit(3.))
            .bg(rgb(color))
            .border_1()
            .border_color(rgb(palette::BORDER).opacity(0.4))
            .w(unit(width))
            .h(unit(16.))
            .child(popover)
    }
}

#[derive(Clone, Copy)]
enum LayerToggle {
    Mute,
    Solo,
}
