use super::{Chain, MixerPanel, inserts::Scope};
use crate::style::{palette, unit};
use blue_data::project::{MixerChannel, MixerChannelKind, MixerEdit, MixerEntryKind, MixerTap};
use gpui_kit::{component::checkbox::Checkbox, prelude::FluentBuilder, *};

const STRIP_WIDTH: f32 = 88.;
// Group, name, mute/solo, two labeled chains, level and output.
const MIN_STRIP_HEIGHT: f32 = 25. + 25. + 16. + 2. * (19. + CHAIN_HEIGHT) + 96. + 24.;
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
        let mut index = 0;
        let groups = channels
            .chunk_by(|a, b| a.kind == b.kind && a.track_group_start == b.track_group_start)
            .filter_map(|group| {
                let start = index;
                index += group.len();
                (group[0].kind != MixerChannelKind::Master).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .border_r_1()
                        .border_color(rgba(palette::DIVIDER))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .h(unit(25.))
                                .flex_none()
                                .px(unit(8.))
                                .bg(rgb(palette::SIDEBAR))
                                .border_b_1()
                                .border_color(rgba(palette::DIVIDER))
                                .text_size(unit(13.))
                                .font_weight(FontWeight::BOLD)
                                .child(div().truncate().child(
                                    if group[0].group.trim().is_empty() {
                                        "Track Layer Group".to_owned()
                                    } else {
                                        group[0].group.clone()
                                    },
                                )),
                        )
                        .child(div().flex().flex_1().min_h_0().children(
                            group.iter().enumerate().map(|(offset, channel)| {
                                self.strip(start + offset, channel, &scope, cx)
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
                    .child(self.strip(index, channel, &scope, cx))
            });

        panel.child(self.toolbar(&scope, cx)).child(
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
                        .min_h(unit(MIN_STRIP_HEIGHT))
                        .child(
                            div()
                                .id("mixer-channels-scroll")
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
    }
}

impl MixerPanel {
    fn toolbar(&self, scope: &Scope, cx: &Context<Self>) -> Div {
        let state = &self.state.as_ref().unwrap().mixer;
        let scope = scope.clone();
        let view = cx.weak_entity();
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
            .text_size(unit(13.))
            .text_color(rgb(palette::MUTED))
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "mixer-enabled".into())
                    .child(
                        Checkbox::new("mixer-enabled")
                            .checked(state.enabled)
                            .label("Enabled")
                            .text_size(unit(13.))
                            .on_change(move |checked, window, cx| {
                                let _ = view.update(cx, |panel, cx| {
                                    panel.publish(
                                        &scope,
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
                    .child(
                        div()
                            .debug_selector(|| "mixer-extra-render-time".into())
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
                            .child(div().truncate().child(state.extra_render_time.to_string())),
                    ),
            )
    }

    fn strip(
        &self,
        index: usize,
        channel: &MixerChannel,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Div {
        let master = channel.kind == MixerChannelKind::Master;
        let display = display_name(channel, index);
        div()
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
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(unit(25.))
                    .px(unit(2.))
                    .bg(rgb(palette::SURFACE))
                    .border_b_1()
                    .border_color(rgba(palette::DIVIDER))
                    .text_size(unit(13.))
                    .font_weight(FontWeight::BOLD)
                    .child(div().truncate().child(display)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(unit(16.))
                    .items_center()
                    .justify_center()
                    .gap(unit(4.))
                    .child(indicator(
                        "M",
                        "Muted",
                        channel.muted,
                        palette::LAYER_MUTE,
                        palette::LAYER_MUTE_TEXT,
                    ))
                    .when(!master, |strip| {
                        strip.child(indicator(
                            "S",
                            "Solo",
                            channel.solo,
                            palette::LAYER_SOLO,
                            palette::LAYER_SOLO_TEXT,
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
            .child(level(channel.level, index))
            .child(self.chain_view(
                Chain {
                    channel: index,
                    tap: MixerTap::Post,
                },
                channel,
                scope,
                cx,
            ))
            .when(!master, |strip| strip.child(output(&channel.output, index)))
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
            .child(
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
                            .id(SharedString::from(entry.id.clone()))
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
                            .text_size(unit(11.))
                            .cursor_pointer()
                            .when_else(
                                selected,
                                |row| row.bg(rgba(palette::SELECTION)),
                                |row| {
                                    row.hover(|style| style.bg(rgb(palette::FOCUS).opacity(0.10)))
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
                                        .child("↗"),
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
                            .on_click(cx.listener(move |panel, event: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                if click.current(panel, window, cx) {
                                    panel.select(chain, Some(&row_target), window, cx);
                                    if !send && event.click_count() == 2 {
                                        panel.request_interface(&row_target, &click, window, cx);
                                    }
                                }
                            }));
                        Self::entry_menu(row, chain, target, scope.clone(), cx.weak_entity())
                    })),
            )
    }
}

pub(super) fn display_name(channel: &MixerChannel, index: usize) -> String {
    if channel.kind == MixerChannelKind::Master {
        "Master".into()
    } else if !channel.name.trim().is_empty() {
        channel.name.clone()
    } else if let Some(start) = channel.track_group_start {
        format!("Track {}", index - start + 1)
    } else {
        "Unnamed".into()
    }
}

fn section_label(label: String) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(unit(19.))
        .text_size(unit(11.))
        .text_color(rgb(LABEL_COLOR))
        .child(label)
}

fn indicator(
    label: &'static str,
    name: &'static str,
    active: bool,
    fill: u32,
    text: u32,
) -> Stateful<Div> {
    div()
        .id(label)
        .role(Role::Label)
        .aria_label(format!("{name}: {}", if active { "On" } else { "Off" }))
        .flex()
        .items_center()
        .justify_center()
        .w(unit(20.))
        .h(unit(16.))
        .border_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .rounded(unit(3.))
        .text_size(unit(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(palette::MUTED))
        .when(active, |item| item.bg(rgb(fill)).text_color(rgb(text)))
        .child(label)
}

fn level(db: f64, index: usize) -> Div {
    // Same cubic dB taper as the Electron fader. Only the painted position
    // is clamped, so the numeric readout preserves the authored value.
    let fraction = if db.is_finite() {
        ((db + 96.) / 108.).clamp(0., 1.).powi(3) as f32
    } else {
        0.
    };
    div()
        .debug_selector(move || format!("mixer-level-{index}"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h(unit(96.))
        .items_center()
        .border_y_1()
        .border_color(rgba(palette::DIVIDER))
        .child(section_label("LEVEL".into()))
        .child(
            div().flex_1().min_h_0().w(unit(24.)).py(unit(8.)).child(
                div()
                    .relative()
                    .h_full()
                    .w_full()
                    .child(
                        div()
                            .absolute()
                            .left(unit(11.))
                            .top_0()
                            .bottom_0()
                            .w(unit(2.))
                            .bg(rgba(palette::DIVIDER)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(unit(1.))
                            .top(relative(1. - fraction))
                            .mt(unit(-5.))
                            .w(unit(22.))
                            .h(unit(10.))
                            .rounded(unit(1.))
                            .border_1()
                            .border_color(rgb(INPUT_FILL))
                            .bg(rgb(palette::FOREGROUND))
                            .flex()
                            .items_center()
                            .child(div().w_full().h(unit(1.)).bg(rgb(palette::PANEL_HEADER))),
                    ),
            ),
        )
        .child(
            div()
                .flex_none()
                .h(unit(20.))
                .text_size(unit(11.))
                .text_color(rgb(palette::MUTED))
                .child(format!("{db:.2} dB")),
        )
}

fn output(name: &str, index: usize) -> Div {
    div()
        .debug_selector(move || format!("mixer-output-{index}"))
        .flex()
        .flex_none()
        .h(unit(24.))
        .items_center()
        .gap(unit(4.))
        .px(unit(4.))
        .border_t_1()
        .border_color(rgba(palette::DIVIDER))
        .child(
            div()
                .w(unit(12.))
                .flex_none()
                .text_size(unit(12.))
                .text_color(rgb(palette::MUTED))
                .child("→"),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(unit(3.))
                .rounded(unit(3.))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .bg(rgb(INPUT_FILL))
                .text_size(unit(11.))
                .child(div().truncate().child(name.to_owned())),
        )
}
