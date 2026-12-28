use super::{
    Chain, MixerPanel,
    drafts::{Field, MixerDraft, format_beats},
    inserts::Scope,
    level::MIN_HEIGHT as MIN_FADER_HEIGHT,
    meters::view::PEAK_HEIGHT,
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{MixerChannel, MixerChannelKind, MixerEdit, MixerEntryKind, MixerTap};
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size as ControlSize,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        checkbox::Checkbox,
        input::{AnyInputState, Input},
    },
    prelude::FluentBuilder,
    *,
};

const STRIP_WIDTH: f32 = 88.;
// Group, name, mute/solo, two labeled chains, level and output.
const LEVEL_HEIGHT: f32 = 19. + MIN_FADER_HEIGHT + 20. + 2.;
const MIN_STRIP_HEIGHT: f32 = 25. + 25. + 16. + 2. * (19. + CHAIN_HEIGHT) + LEVEL_HEIGHT + 24.;
const CHAIN_HEIGHT: f32 = 50.;
const INPUT_FILL: u32 = 0x0a0f1a;
const STRIP_FILL: u32 = 0x0d1524;
const LABEL_COLOR: u32 = 0x8a99b5;

impl Render for MixerPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .id("mixer-panel")
            .debug_selector(|| "mixer-panel".into())
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(palette::CANVAS))
            .text_color(rgb(palette::FOREGROUND));
        let Some(state) = &self.state else {
            return panel.child(div().p(unit(12.)).child("No mixer to display."));
        };
        let Some(scope) = Scope::new(self, window, cx) else {
            return panel;
        };

        let channels = &state.mixer.channels;
        let peak_height = if state.mixer.meters_enabled {
            PEAK_HEIGHT
        } else {
            0.
        };
        let rem = window.rem_size();
        let mut index = 0;
        let mut group_index: usize = 0;
        let groups = channels
            .chunk_by(|a, b| a.kind == b.kind && a.track_group_start == b.track_group_start)
            .filter_map(|group| {
                let start = index;
                index += group.len();
                let current_group = group_index;
                group_index += 1;
                (group[0].kind != MixerChannelKind::Master).then(|| {
                    let group_label = if group[0].kind == MixerChannelKind::Submix {
                        "Subchannels".to_owned()
                    } else if group[0].group.trim().is_empty() {
                        "Track Layer Group".to_owned()
                    } else {
                        group[0].group.clone()
                    };
                    let association = group[0].group_association.clone();
                    let header_scope = scope.clone();
                    let header_label = group_label.clone();
                    let header = div()
                        .id(("mixer-group-header", current_group))
                        .debug_selector(move || format!("mixer-group-header-{current_group}"))
                        .flex()
                        .items_center()
                        .h(unit(25.))
                        .flex_none()
                        .px(unit(8.))
                        .bg(rgb(palette::SIDEBAR))
                        .border_b_1()
                        .border_color(rgba(palette::DIVIDER))
                        .blue_text(TextRole::Headline)
                        .when_some(association, |header, association| {
                            header
                                .cursor_pointer()
                                .tooltip(|window, cx| {
                                    crate::style::hint("Double-click to rename group")
                                        .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |panel, event: &MouseDownEvent, window, cx| {
                                            if event.click_count == 2 {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                                panel.start_group_rename_draft(
                                                    &header_scope,
                                                    association.clone(),
                                                    header_label.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        },
                                    ),
                                )
                        })
                        .child(div().truncate().child(group_label));
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .border_r_1()
                        .border_color(rgba(palette::DIVIDER))
                        .child(header)
                        .child(div().flex().flex_1().min_h_0().children(
                            group.iter().enumerate().map(|(offset, channel)| {
                                self.strip(
                                    start + offset,
                                    channel,
                                    state.mixer.enabled,
                                    window,
                                    &scope,
                                    cx,
                                )
                            }),
                        ))
                })
            });
        let master = channels
            .iter()
            .enumerate()
            .find(|(_, channel)| channel.kind == MixerChannelKind::Master)
            .map(|(index, channel)| {
                div()
                    .flex()
                    .flex_none()
                    .debug_selector(|| "mixer-master".into())
                    .child(div().w(unit(2.)).bg(rgb(palette::FOCUS)))
                    .child(self.strip(index, channel, state.mixer.enabled, window, &scope, cx))
            });

        let status = self
            .status
            .clone()
            .or_else(|| self.move_issue.clone())
            .map(SharedString::from)
            .or_else(|| self.mixer_warning.clone());
        let rename_dialog = self.group_rename_dialog(cx);
        panel
            .relative()
            .capture_key_down(cx.listener(|panel, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab"
                    && let Some(draft) = &panel.draft
                    && matches!(draft.kind, Field::GroupRename { .. })
                {
                    draft.cycle_focus(event.keystroke.modifiers.shift, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                } else if event.keystroke.key == "escape"
                    && !event.keystroke.modifiers.shift
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.control
                    && let Some(draft) = &panel.draft
                    && !draft.is_composing(cx)
                {
                    panel.cancel_draft(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.toolbar(&scope, rem, cx))
            .when_some(status, |panel, message| {
                panel.child(
                    div()
                        .id("mixer-status")
                        .debug_selector(|| "mixer-status".into())
                        .role(Role::Status)
                        .flex_none()
                        .px(unit(8.))
                        .py(unit(4.))
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::WARNING))
                        .child(message),
                )
            })
            .child(
                div()
                    .id("mixer-main")
                    .debug_selector(|| "mixer-main".into())
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .h_full()
                            .min_h(unit(
                                MIN_STRIP_HEIGHT + self.pan_section_height() + peak_height,
                            ))
                            .child(
                                div()
                                    .id("mixer-channels-scroll")
                                    .track_scroll(&self.channel_scroll)
                                    .debug_selector(|| "mixer-channels-scroll".into())
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_x_scroll()
                                    .children(groups),
                            )
                            .children(master),
                    ),
            )
            .when_some(rename_dialog, |panel, dialog| panel.child(dialog))
            .child(Self::capture_slider_mouse(cx))
    }
}

impl MixerPanel {
    fn toolbar(&self, scope: &Scope, rem: Pixels, cx: &Context<Self>) -> Div {
        let state = &self.state.as_ref().unwrap().mixer;
        let scope_enabled = scope.clone();
        let scope_tail = scope.clone();
        let view = cx.weak_entity();
        let tail_input = match &self.draft {
            Some(MixerDraft {
                kind: Field::ExtraRenderTime,
                input: AnyInputState::Input(input),
                ..
            }) => Some(input.clone()),
            _ => None,
        };
        let tail_box = if let Some(input) = tail_input {
            div()
                .debug_selector(|| "mixer-extra-render-time".into())
                .w(unit(72.))
                .h(unit(22.))
                .flex()
                .items_center()
                .rounded(unit(3.))
                .border_1()
                .border_color(rgb(palette::FOCUS))
                .bg(rgb(INPUT_FILL))
                .text_color(rgb(palette::FOREGROUND))
                .child(
                    Styled::h(Input::new(&input), unit(20.))
                        .px(unit(2.))
                        .py(unit(1.))
                        .appearance(false)
                        .aria_label("Extra render time")
                        .blue_text(TextRole::Body),
                )
                .into_any_element()
        } else {
            div()
                .id("mixer-extra-render-time")
                .debug_selector(|| "mixer-extra-render-time".into())
                .role(Role::TextInput)
                .aria_label("Extra render time")
                .tab_index(0)
                .w(unit(72.))
                .h(unit(22.))
                .flex()
                .items_center()
                .px(unit(6.))
                .rounded(unit(3.))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .bg(rgb(INPUT_FILL))
                .text_color(rgb(palette::FOREGROUND))
                .cursor_pointer()
                .on_click(cx.listener(move |panel, _, window, cx| {
                    panel.start_extra_render_time_draft(&scope_tail, window, cx);
                }))
                .child(
                    div()
                        .truncate()
                        .child(format_beats(state.extra_render_time)),
                )
                .into_any_element()
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .flex_wrap()
            .min_h(unit(38.))
            .px(unit(12.))
            .py(unit(6.))
            .gap_x(unit(16.))
            .gap_y(unit(4.))
            .bg(rgb(palette::SIDEBAR))
            .border_b_1()
            .border_color(rgba(palette::DIVIDER))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::MUTED))
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "mixer-enabled".into())
                    .child(
                        Checkbox::new("mixer-enabled")
                            .checked(state.enabled)
                            .blue_label("Enabled")
                            .with_size(ControlSize::Small)
                            .gap(unit(4.))
                            .text_color(rgb(palette::MUTED))
                            .blue_text(TextRole::Body)
                            .on_change(move |checked, window, cx| {
                                let _ = view.update(cx, |panel, cx| {
                                    panel.publish(
                                        &scope_enabled,
                                        MixerEdit::SetEnabled { enabled: *checked },
                                        window,
                                        cx,
                                    );
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(unit(6.))
                    .child("Extra render time")
                    .child(tail_box),
            )
            .child(self.add_subchannel_button(scope, rem, cx))
            .child(Self::settings_gear(scope, rem, cx))
    }

    fn strip(
        &self,
        index: usize,
        channel: &MixerChannel,
        mixer_enabled: bool,
        window: &Window,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> AnyElement {
        let rem = window.rem_size();
        let master = channel.kind == MixerChannelKind::Master;
        let (display, is_fallback) = display_name_parts(channel, index);
        let displayed_level = self.displayed_level(channel);
        let meters = self.state.as_ref().unwrap().mixer.meters_enabled;
        let peak = meters
            .then(|| self.meter_peak(index, channel, &display, scope, cx))
            .flatten();
        let meter = meters
            .then(|| self.meter_area(index, channel, &display, scope, cx))
            .flatten();
        let level_height = LEVEL_HEIGHT + if meters { PEAK_HEIGHT } else { 0. };
        let strip = div()
            .id(SharedString::from(format!("mixer-strip-{}", channel.id)))
            .debug_selector(move || format!("mixer-strip-{index}"))
            .flex()
            .flex_col()
            .flex_none()
            .w(unit(STRIP_WIDTH))
            .h_full()
            .overflow_hidden()
            .border_r_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(STRIP_FILL))
            .child(self.strip_name(index, channel, &display, is_fallback, scope, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(unit(16.))
                    .items_center()
                    .justify_center()
                    .gap(unit(4.))
                    .child(mute_button(
                        index,
                        channel,
                        &display,
                        mixer_enabled,
                        rem,
                        scope,
                        cx,
                    ))
                    .when(!master && channel.solo_available, |strip| {
                        strip.child(solo_button(
                            index,
                            channel,
                            &display,
                            mixer_enabled,
                            rem,
                            scope,
                            cx,
                        ))
                    }),
            )
            .child(self.chain_view(
                Chain {
                    channel: index,
                    tap: MixerTap::Pre,
                },
                channel,
                scope,
                cx,
            ))
            .when(
                self.state.as_ref().unwrap().mixer.panning_enabled,
                |strip| strip.child(self.pan_section(index, channel, &display, scope, cx)),
            )
            .child(
                div()
                    .debug_selector(move || format!("mixer-level-{index}"))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(unit(level_height))
                    .items_center()
                    .border_y_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(section_label("LEVEL".into()))
                    .children(peak)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h(unit(MIN_FADER_HEIGHT))
                            .w_full()
                            .px(unit(1.))
                            .gap(unit(2.))
                            .justify_center()
                            .child(self.fader(index, channel, &display, displayed_level, scope, cx))
                            .children(meter),
                    )
                    .child(self.level_readout(index, channel, displayed_level, scope, cx)),
            )
            .child(self.chain_view(
                Chain {
                    channel: index,
                    tap: MixerTap::Post,
                },
                channel,
                scope,
                cx,
            ))
            .when(!master, |strip| {
                strip.child(self.output_control(index, channel, &display, window, scope, cx))
            });
        if channel.kind == MixerChannelKind::Submix {
            Self::subchannel_context_menu(strip, channel, scope, cx)
        } else {
            strip.into_any_element()
        }
    }

    fn chain_view(
        &self,
        chain: Chain,
        channel: &MixerChannel,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Div {
        let id = chain.ui_id();
        let list = self.chain_state(chain);
        let click = scope.clone();
        let keys = scope.clone();
        let items = match chain.tap {
            MixerTap::Pre => &channel.pre,
            MixerTap::Post => &channel.post,
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(section_label(chain.label().to_ascii_uppercase()))
            .child(Self::entry_menu(
                self.chain_commands(
                    div()
                        .id(SharedString::from(format!("mixer-chain-{id}")))
                        .debug_selector(move || format!("mixer-chain-{id}"))
                        .track_focus(&list.focus)
                        .role(Role::ListBox)
                        .aria_label(format!(
                            "{} chain for {}",
                            chain.label(),
                            display_name(channel, chain.channel)
                        ))
                        .flex()
                        .flex_col()
                        .flex_none()
                        .h(unit(CHAIN_HEIGHT))
                        // GPUI counts padding, but not the top focus border that
                        // shifts each row down one pixel, in the scroll extent.
                        .pb(px(1.))
                        .track_scroll(&list.scroll)
                        .overflow_y_scroll()
                        .bg(rgb(palette::CANVAS))
                        .border_1()
                        .border_color(transparent_black())
                        .focus(|style| {
                            style
                                .border_color(rgb(palette::FOCUS))
                                .bg(rgb(palette::FOCUS).opacity(0.06))
                        })
                        .on_click(cx.listener(move |panel, _, window, cx| {
                            if click.current(panel, window, cx) {
                                panel.select(chain, None, window, cx);
                            }
                        }))
                        .on_key_down(cx.listener(move |panel, event, window, cx| {
                            panel.chain_key(chain, &keys, event, window, cx);
                        }))
                        .children(items.iter().enumerate().map(|(index, entry)| {
                            let id = format!("{}-{index}", chain.ui_id());
                            let target = entry.id.clone();
                            let selected = self.selected.as_deref() == Some(target.as_str());
                            let click = scope.clone();
                            let row_target = target.clone();
                            let row_selector = format!("mixer-entry-{id}");
                            let entry_selector = format!("mixer-entry-selected-{id}");
                            let send = entry.kind == MixerEntryKind::Send;
                            let accessibility = format!(
                                "{}{} {}",
                                if !entry.enabled { "Bypassed " } else { "" },
                                if send { "send to" } else { "effect" },
                                entry.name
                            );
                            let row = div()
                                .id(scope.row_id(&entry.id))
                                .capture_any_mouse_down(cx.listener(
                                    |panel, event: &MouseDownEvent, window, cx| {
                                        if event.button == MouseButton::Left
                                            && panel.row_activation.is_none()
                                        {
                                            panel.row_activation =
                                                Some(cx.observe_window_activation(
                                                    window,
                                                    |panel, window, cx| {
                                                        if !window.is_window_active() {
                                                            // A release outside the app may never arrive. Expire
                                                            // GPUI's pending press before it can arm a row move.
                                                            panel.row_epoch =
                                                                panel.row_epoch.wrapping_add(1);
                                                            cx.notify();
                                                        }
                                                    },
                                                ));
                                        }
                                    },
                                ))
                                .debug_selector(move || row_selector.clone())
                                .role(Role::ListBoxOption)
                                .aria_selected(selected)
                                .aria_label(accessibility)
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(unit(3.))
                                .h(unit(24.))
                                .px(unit(4.))
                                .border_b_1()
                                .border_color(rgba(palette::FAINT_DIVIDER))
                                .blue_text(TextRole::Subheadline)
                                .cursor_pointer()
                                .when_else(
                                    selected,
                                    |row| row.bg(rgba(palette::SELECTION)),
                                    |row| {
                                        row.hover(|style| {
                                            style.bg(rgb(palette::FOCUS).opacity(0.10))
                                        })
                                    },
                                )
                                .when(!entry.enabled, |row| {
                                    row.italic().text_color(rgb(LABEL_COLOR))
                                })
                                .when(send, |row| {
                                    row.child(
                                        div()
                                            .flex_none()
                                            .text_color(rgb(palette::WARNING))
                                            .font_weight(FontWeight::NORMAL)
                                            .child("S"),
                                    )
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .when(selected, |name| {
                                            name.debug_selector(move || entry_selector.clone())
                                        })
                                        .child(entry.name.clone()),
                                )
                                .on_click(cx.listener(
                                    move |panel, event: &ClickEvent, window, cx| {
                                        cx.stop_propagation();
                                        if click.current(panel, window, cx) {
                                            panel.select(chain, Some(&row_target), window, cx);
                                            if send && event.click_count() == 2 {
                                                panel.open_send_editor(
                                                    &click,
                                                    chain,
                                                    &row_target,
                                                    window,
                                                    cx,
                                                );
                                            } else if event.click_count() == 2 {
                                                panel.request_interface(
                                                    &row_target,
                                                    &click,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }
                                    },
                                ));
                            #[cfg(test)]
                            let row = {
                                use crate::workbench::mixer_test::paint_measurement;

                                if let Some(state) = &self.state
                                    && paint_measurement::tracks_row(&target)
                                {
                                    let key = target.clone();
                                    let name = entry.name.clone();
                                    let revision = state.stamp.revision;
                                    // Paint beside the real label with the same prepared data.
                                    row.relative().child(
                                        canvas(
                                            |_, _, _| {},
                                            move |_, (), window, _| {
                                                paint_measurement::row_painted(
                                                    window.window_handle(),
                                                    &key,
                                                    revision,
                                                    &name,
                                                );
                                            },
                                        )
                                        .absolute()
                                        .top_0()
                                        .left_0()
                                        .size_full(),
                                    )
                                } else {
                                    row
                                }
                            };
                            let row = self.entry_drag(row, chain, entry, scope, cx);
                            let row = self.effect_library_drop(
                                row,
                                chain,
                                Some((index, target.clone())),
                                scope,
                                cx,
                            );
                            Self::entry_menu(
                                row,
                                chain,
                                Some(target),
                                scope.clone(),
                                cx.weak_entity(),
                            )
                        })),
                    chain,
                    scope,
                    cx,
                ),
                chain,
                None,
                scope.clone(),
                cx.weak_entity(),
            ))
    }
    fn group_rename_dialog(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Some(MixerDraft {
            kind: Field::GroupRename {
                error, cancel, ok, ..
            },
            input: AnyInputState::Input(input),
            ..
        }) = &self.draft
        else {
            return None;
        };
        let input = input.clone();
        let input_id = input.entity_id();
        let error = error.clone();
        Some(
            div()
                .id("mixer-group-rename-backdrop")
                .occlude()
                .tab_group()
                .debug_selector(|| "mixer-group-rename-dialog".into())
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(crate::style::palette::MIXER_SCRIM))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|panel, _, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        panel.cancel_draft(window, cx);
                    }),
                )
                .child(
                    div()
                        .w(unit(360.))
                        .rounded(unit(8.))
                        .border_1()
                        .border_color(rgb(palette::BORDER))
                        .bg(rgb(palette::BACKGROUND))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .px(unit(16.))
                                .py(unit(12.))
                                .border_b_1()
                                .border_color(rgba(palette::DIVIDER))
                                .blue_text(TextRole::Headline)
                                .text_color(rgb(palette::FOREGROUND))
                                .child("Edit Track Layer Group Name"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(unit(6.))
                                .px(unit(16.))
                                .py(unit(12.))
                                .child(
                                    div()
                                        .debug_selector(|| "mixer-group-rename-input".into())
                                        .h(unit(26.))
                                        .px(unit(8.))
                                        .rounded(unit(3.))
                                        .border_1()
                                        .border_color(rgb(palette::FOCUS).opacity(0.4))
                                        .bg(rgb(palette::SURFACE).opacity(0.6))
                                        .child(
                                            Styled::h(Input::new(&input), unit(24.))
                                                .px(unit(2.))
                                                .py(unit(2.))
                                                .appearance(false)
                                                .aria_label("Group name")
                                                .blue_text(TextRole::Body),
                                        ),
                                )
                                .when_some(error, |body, message| {
                                    body.child(
                                        div()
                                            .debug_selector(|| "mixer-group-rename-error".into())
                                            .blue_text(TextRole::Callout)
                                            .text_color(rgb(palette::WARNING))
                                            .child(message),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(unit(8.))
                                .px(unit(16.))
                                .py(unit(12.))
                                .border_t_1()
                                .border_color(rgba(palette::DIVIDER))
                                .child(
                                    Button::new("mixer-group-rename-cancel")
                                        .track_focus(cancel)
                                        .debug_selector(|| "mixer-group-rename-cancel".into())
                                        .compact()
                                        .h(unit(26.))
                                        .px(unit(12.))
                                        .blue_text(TextRole::Body)
                                        .custom(
                                            ButtonCustomVariant::new(cx)
                                                .color(rgb(palette::SURFACE).into())
                                                .foreground(rgb(palette::MUTED).into())
                                                .hover(rgb(palette::BUTTON_HOVER).into()),
                                        )
                                        .border_1()
                                        .border_color(rgb(palette::BORDER))
                                        .child("Cancel")
                                        .on_click(cx.listener(|panel, _, window, cx| {
                                            panel.cancel_draft(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("mixer-group-rename-ok")
                                        .track_focus(ok)
                                        .debug_selector(|| "mixer-group-rename-ok".into())
                                        .compact()
                                        .h(unit(26.))
                                        .px(unit(12.))
                                        .blue_text(TextRole::Body)
                                        .custom(
                                            ButtonCustomVariant::new(cx)
                                                .color(rgb(palette::FOCUS).into())
                                                .foreground(rgb(palette::FOREGROUND).into())
                                                .hover(rgb(palette::BUTTON_HOVER).into()),
                                        )
                                        .border_1()
                                        .border_color(rgb(palette::FOCUS).opacity(0.6))
                                        .child("OK")
                                        .on_click(cx.listener(move |panel, _, window, cx| {
                                            panel.confirm(input_id, window, cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

pub(in crate::workbench) fn display_name(channel: &MixerChannel, index: usize) -> String {
    display_name_parts(channel, index).0
}

pub(in crate::workbench) fn mute_tooltip(
    channel: &MixerChannel,
    display: &str,
    enabled: bool,
) -> String {
    if !enabled {
        "Enable the Mixer for mute to affect audio".into()
    } else if channel.output_excluded_by_solo && channel.has_included_send {
        if channel.reaches_audible_output {
            format!("{display} dry output is excluded by solo. Its send still reaches Master.")
        } else {
            format!("{display} dry output is excluded by solo. Its send is included but blocked.")
        }
    } else if channel.output_excluded_by_solo {
        format!("{display} output is excluded by solo")
    } else {
        format!("{display} Mute")
    }
}

fn mute_button(
    index: usize,
    channel: &MixerChannel,
    display: &str,
    mixer_enabled: bool,
    rem: Pixels,
    scope: &Scope,
    cx: &Context<MixerPanel>,
) -> Div {
    let aria_label = format!("{display} Mute");
    let tooltip = mute_tooltip(channel, display, mixer_enabled);
    let excluded_with_send = mixer_enabled
        && channel.output_excluded_by_solo
        && channel.has_included_send
        && channel.reaches_audible_output;
    let excluded_silent = mixer_enabled && channel.output_excluded_by_solo && !excluded_with_send;
    let target = channel.id.clone();
    let next_muted = !channel.muted;
    let origin = scope.clone();
    div()
        .debug_selector(move || format!("mixer-mute-{index}"))
        .flex_none()
        .rounded(unit(3.))
        .w(unit(20.))
        .h(unit(16.))
        .when(channel.muted, |el| el.bg(rgb(palette::LAYER_MUTE)))
        .when(!channel.muted && excluded_with_send, |el| {
            el.border_1()
                .border_color(rgb(palette::WARNING).opacity(0.75))
        })
        .when(!channel.muted && excluded_silent, |el| {
            el.border_1()
                .border_color(rgba(palette::FAINT_DIVIDER))
                .opacity(0.6)
        })
        .when(
            !channel.muted && !excluded_with_send && !excluded_silent,
            |el| el.border_1().border_color(rgba(palette::FAINT_DIVIDER)),
        )
        .child(
            Button::new(("mixer-mute", index))
                .ghost()
                .compact()
                .min_w_0()
                .w(unit(if channel.muted { 20. } else { 18. }))
                .h(unit(if channel.muted { 16. } else { 14. }))
                .p_0()
                .rounded(rem * crate::style::rem_value(2.))
                .disabled(!mixer_enabled)
                .toggled(channel.muted)
                .accessibility_label(aria_label)
                .tooltip(tooltip)
                .child(
                    div()
                        .blue_text(TextRole::Subheadline)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(rgb(if channel.muted {
                            palette::LAYER_MUTE_TEXT
                        } else if excluded_with_send {
                            palette::WARNING
                        } else {
                            palette::MUTED
                        }))
                        .child("M"),
                )
                .on_click(cx.listener(move |panel, _, window, cx| {
                    cx.stop_propagation();
                    panel.publish(
                        &origin,
                        MixerEdit::SetChannelGates {
                            target: target.clone(),
                            muted: Some(next_muted),
                            solo: None,
                        },
                        window,
                        cx,
                    );
                })),
        )
}

fn solo_button(
    index: usize,
    channel: &MixerChannel,
    display: &str,
    mixer_enabled: bool,
    rem: Pixels,
    scope: &Scope,
    cx: &Context<MixerPanel>,
) -> Div {
    let aria_label = format!("{display} Solo");
    let tooltip = if !mixer_enabled {
        "Mixer is disabled; enable the mixer for solo to affect audio".to_owned()
    } else {
        aria_label.clone()
    };
    let target = channel.id.clone();
    let next_solo = !channel.solo;
    let origin = scope.clone();
    div()
        .debug_selector(move || format!("mixer-solo-{index}"))
        .flex_none()
        .rounded(unit(3.))
        .w(unit(20.))
        .h(unit(16.))
        .when(channel.solo, |el| el.bg(rgb(palette::LAYER_SOLO)))
        .when(!channel.solo, |el| {
            el.border_1().border_color(rgba(palette::FAINT_DIVIDER))
        })
        .child(
            Button::new(("mixer-solo", index))
                .ghost()
                .compact()
                .min_w_0()
                .w(unit(if channel.solo { 20. } else { 18. }))
                .h(unit(if channel.solo { 16. } else { 14. }))
                .p_0()
                .rounded(rem * crate::style::rem_value(2.))
                .disabled(!mixer_enabled)
                .toggled(channel.solo)
                .accessibility_label(aria_label)
                .tooltip(tooltip)
                .child(
                    div()
                        .blue_text(TextRole::Subheadline)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(rgb(if channel.solo {
                            palette::LAYER_SOLO_TEXT
                        } else {
                            palette::MUTED
                        }))
                        .child("S"),
                )
                .on_click(cx.listener(move |panel, _, window, cx| {
                    cx.stop_propagation();
                    panel.publish(
                        &origin,
                        MixerEdit::SetChannelGates {
                            target: target.clone(),
                            muted: None,
                            solo: Some(next_solo),
                        },
                        window,
                        cx,
                    );
                })),
        )
}

fn display_name_parts(channel: &MixerChannel, index: usize) -> (String, bool) {
    if channel.kind == MixerChannelKind::Master {
        ("Master".into(), false)
    } else if !channel.name.trim().is_empty() {
        (channel.name.clone(), false)
    } else if let Some(start) = channel.track_group_start {
        (format!("Track {}", index - start + 1), true)
    } else {
        ("Unnamed".into(), true)
    }
}

fn section_label(label: String) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(unit(19.))
        .blue_text(TextRole::Subheadline)
        .text_color(rgb(LABEL_COLOR))
        .child(label)
}
