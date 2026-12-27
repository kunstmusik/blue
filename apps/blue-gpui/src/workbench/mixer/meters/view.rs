//! Compose meter controls from the current projection and the latest reading.
use super::{
    geometry::{
        CLIP_HEIGHT, CLIP_TOP, DEFAULT_LINE_HEIGHT, RULER_WIDTH, TrackGeometry, lane_geometry,
        meter_width, select_labels,
    },
    profile::{MeterProfile, PROFILES, get_profile},
    state::LaneDisplay,
};
use crate::style::{BlueTypography, TextRole};
use crate::{
    engine::{MeterPassId, meter_layout_supported},
    style::{palette, scale, unit},
    workbench::mixer::{MixerPanel, drafts::Field, inserts::Scope},
};
use blue_data::project::{MixerChannel, MixerEdit};
use gpui_kit::{
    component::{
        ActiveTheme, WindowExt,
        menu::{ContextMenuExt, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

pub(in crate::workbench::mixer) const PEAK_HEIGHT: f32 = 24.;
const METER_WIDTH: f32 = 59.;
const RULER_GAP: f32 = 1.;
const METER_FONT_SIZE: f32 = TextRole::Subheadline.size();
// Signal and overload colors from MeterCanvas.tsx and ChannelStrip.tsx.
const TRACK_FILL: u32 = 0x18181b;
const CLIP_OFF: u32 = 0x27272a;
const CLIP_ON: u32 = 0xef4444;
const CLIP_READOUT_FILL: u32 = 0x82181acc;
const CLIP_READOUT_EDGE: u32 = 0xfb2c36b3;
const CLIP_READOUT_TEXT: u32 = 0xffc9c9;
const K_REFERENCE_TICK: u32 = 0xeab308;
const ZERO_LABEL: u32 = 0xffb900;

#[derive(Clone)]
struct MeterTarget {
    scope: Scope,
    id: String,
    binding: Option<(MeterPassId, String)>,
}

#[derive(Clone, Copy)]
enum MeterAction {
    Clear,
    Disable,
    Profile(&'static str),
}

impl MeterTarget {
    fn current(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        self.scope.current(panel, window, cx)
            && !panel.project.read(cx).prompt_active()
            && panel.level_drag.is_none()
            && panel.pan_drag.is_none()
            && !panel
                .draft
                .as_ref()
                .is_some_and(|draft| matches!(draft.kind, Field::GroupRename { .. }))
            && panel.state.as_ref().is_some_and(|state| {
                state.mixer.meters_enabled
                    && state
                        .mixer
                        .channels
                        .iter()
                        .any(|channel| channel.id == self.id)
            })
    }

    fn apply(
        &self,
        action: MeterAction,
        panel: &mut MixerPanel,
        window: &mut Window,
        cx: &mut Context<MixerPanel>,
    ) {
        if window.has_active_dialog(cx) || !self.current(panel, window, cx) {
            return;
        }
        match action {
            MeterAction::Clear => {
                if let Some((pass, key)) = &self.binding {
                    panel.clear_meter(&self.id, *pass, key, cx);
                }
            }
            MeterAction::Disable => panel.publish(
                &self.scope,
                MixerEdit::SetMetersEnabled { enabled: false },
                window,
                cx,
            ),
            MeterAction::Profile(profile)
                if panel
                    .state
                    .as_ref()
                    .is_some_and(|state| state.mixer.meter_profile != profile) =>
            {
                panel.publish(
                    &self.scope,
                    MixerEdit::SetMeterProfile {
                        profile: profile.to_owned(),
                    },
                    window,
                    cx,
                )
            }
            _ => {}
        }
    }

    fn interactive(
        self,
        control: Stateful<Div>,
        focus: &FocusHandle,
        cx: &Context<MixerPanel>,
    ) -> AnyElement {
        let pointer = self.clone();
        let view = cx.weak_entity();
        let menu_focus = focus.clone();
        control
            .role(Role::Button)
            .track_focus(focus)
            .tab_index(0)
            .cursor_pointer()
            .on_click(cx.listener(move |panel, _, window, cx| {
                pointer.apply(MeterAction::Clear, panel, window, cx);
            }))
            .context_menu(move |menu, window, cx| {
                if window.has_active_dialog(cx) {
                    return menu;
                }
                let Some(panel) = view.upgrade() else {
                    return menu;
                };
                if !self.current(panel.read(cx), window, cx) {
                    return menu;
                }
                let Some(scope) = MixerPanel::prepare_popup(&panel, &self.scope, window, cx) else {
                    return menu;
                };
                let panel = panel.read(cx);
                let meter_profile = &panel.state.as_ref().unwrap().mixer.meter_profile;
                let item = |selector: String, label: &'static str, action| {
                    let target = MeterTarget {
                        scope: scope.clone(),
                        ..self.clone()
                    };
                    let panel = view.clone();
                    let help = match action {
                        MeterAction::Profile(key) => Some(get_profile(key).description()),
                        _ => None,
                    };
                    let spoken = help
                        .as_ref()
                        .map_or_else(|| label.to_string(), |text| format!("{label}. {text}"));
                    PopupMenuItem::element(move |_, _| {
                        let selector = selector.clone();
                        div()
                            .id(SharedString::from(selector.clone()))
                            .debug_selector(move || selector.clone())
                            .child(crate::style::popup::label(label))
                            .when_some(help.clone(), |row, text| {
                                row.tooltip(move |window, cx| {
                                    crate::style::hint(text.clone()).build(window, cx)
                                })
                            })
                    })
                    .accessibility_label(spoken)
                    .on_click(move |_, window, cx| {
                        let _ =
                            panel.update(cx, |panel, cx| target.apply(action, panel, window, cx));
                    })
                };
                let menu = crate::menus::popup_with_minimum(menu, window, 208.)
                    .action_context(menu_focus.clone())
                    .item(item(
                        "mixer-meter-clear".into(),
                        "Clear Meter",
                        MeterAction::Clear,
                    ))
                    .item(item(
                        "mixer-meter-disable".into(),
                        "Disable Meters",
                        MeterAction::Disable,
                    ))
                    .separator()
                    .label("Meter Profile");
                PROFILES.into_iter().fold(menu, |menu, profile| {
                    menu.item(
                        item(
                            format!("mixer-meter-profile-{}", profile.key),
                            profile.label,
                            MeterAction::Profile(profile.key),
                        )
                        .checked(profile.key == meter_profile),
                    )
                })
            })
            .occlude(true)
            .into_any_element()
    }

    // GPUI retains presses by element ID across redraws. Undo can reuse a
    // logical strip within this pass while the worker installs a new tap.
    fn trigger_id(&self, name: &'static str) -> ElementId {
        let id = &self.id;
        match &self.binding {
            Some((MeterPassId { run, pass }, key)) => {
                format!("{name}-{run}-{pass}-{key}-{id}").into()
            }
            None => format!("{name}-unbound-{id}").into(),
        }
    }
}

fn meter_help(unavailable: bool) -> &'static str {
    if unavailable {
        "Meter readings unavailable. Shift+F10 opens meter options."
    } else {
        "Enter or Space clears this meter. Shift+F10 opens meter options."
    }
}

impl MixerPanel {
    fn meter_target(&self, scope: &Scope, id: &str) -> MeterTarget {
        let state = &self.meters.state;
        MeterTarget {
            scope: scope.clone(),
            id: id.to_owned(),
            binding: state
                .pass()
                .zip(state.strip(id).map(|strip| strip.csd_key.clone())),
        }
    }

    pub(in crate::workbench::mixer) fn meter_peak(
        &self,
        index: usize,
        channel: &MixerChannel,
        display: &str,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let focus = self.meters.peak_focus(&channel.id)?;
        let reading = self.meters.state.strip(&channel.id);
        let unavailable = self.meters.unavailable_for(&channel.id);
        let clipped = reading.is_some_and(|reading| reading.is_clipped());
        let peak = if unavailable {
            "—"
        } else {
            reading.map_or("-inf", |reading| reading.numeric_peak())
        };
        let hint = if unavailable {
            "Meter readings unavailable for this strip"
        } else {
            "Held peak in dBFS (Click to clear)"
        };
        let label = if unavailable {
            format!("Held peak for {display} unavailable")
        } else if clipped {
            format!("Held peak for {display} {peak} dBFS, clipped")
        } else {
            format!("Held peak for {display} {peak} dBFS")
        };
        let target = self.meter_target(scope, &channel.id);
        let peak = div()
            .id(target.trigger_id("mixer-meter-peak"))
            .debug_selector(move || format!("mixer-meter-peak-{index}"))
            .aria_label(label)
            .aria_description(meter_help(unavailable))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(unit(20.))
            .my(unit(2.))
            .min_w(unit(36.))
            .px(unit(4.))
            .border_1()
            .rounded(unit(4.))
            .font_family(cx.theme().mono_font_family.clone())
            .blue_text(TextRole::Subheadline)
            .line_height(unit(DEFAULT_LINE_HEIGHT))
            .when(clipped, |peak| {
                peak.bg(rgba(CLIP_READOUT_FILL))
                    .border_color(rgba(CLIP_READOUT_EDGE))
                    .text_color(rgb(CLIP_READOUT_TEXT))
                    .font_weight(FontWeight::BOLD)
            })
            .when(!clipped, |peak| {
                peak.bg(rgb(palette::SURFACE).opacity(0.7))
                    .border_color(rgba(palette::DIVIDER))
                    .text_color(rgb(palette::MUTED))
                    .hover(|p| {
                        p.bg(rgb(palette::SURFACE))
                            .text_color(rgb(palette::FOREGROUND))
                    })
            })
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .tooltip(move |window, cx| crate::style::hint(hint).build(window, cx))
            .child(peak.to_owned());
        Some(target.interactive(peak, focus, cx))
    }

    pub(in crate::workbench::mixer) fn meter_area(
        &self,
        index: usize,
        channel: &MixerChannel,
        display: &str,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let focus = self.meters.focus(&channel.id)?;
        let settings = &self.state.as_ref()?.mixer;
        let profile = get_profile(&settings.meter_profile);
        let readings = self
            .meters
            .state
            .strip(&channel.id)
            .map_or_else(Vec::new, |strip| strip.lanes().collect::<Vec<_>>());
        // Unmeasured strips use authored geometry, subject to the same
        // finite channel bound as the acquisition protocol.
        let outputs = if readings.is_empty() {
            settings
                .output_channels
                .filter(|&count| meter_layout_supported(1, count))
                .unwrap_or_default() as usize
        } else {
            readings.len()
        };
        let font = font(cx.theme().mono_font_family.clone());
        let unavailable = self.meters.unavailable_for(&channel.id);
        let status = if unavailable {
            ", unavailable"
        } else if readings.iter().any(|lane| lane.clipped) {
            ", clipped"
        } else {
            ""
        };
        let description = format!("{} {}", profile.description(), meter_help(unavailable));
        let paint = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                paint_meter(bounds, profile, &font, outputs, &readings, window, cx);
            },
        )
        .size_full();
        let target = self.meter_target(scope, &channel.id);
        let meter = div()
            .id(target.trigger_id("mixer-meter"))
            .debug_selector(move || format!("mixer-meter-{index}"))
            .aria_label(format!(
                "Level meter for {display}, {}{status}",
                profile.label
            ))
            .aria_description(description)
            .w(unit(METER_WIDTH))
            .h_full()
            .flex_none()
            .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
            .tooltip(move |window, cx| {
                let action = if unavailable {
                    "Meter readings unavailable"
                } else {
                    "Click to clear"
                };
                crate::style::hint(format!("{} · {action}", profile.label)).build(window, cx)
            })
            .child(paint);
        Some(target.interactive(meter, focus, cx))
    }
}

fn paint_meter(
    bounds: Bounds<Pixels>,
    profile: &MeterProfile,
    font: &Font,
    outputs: usize,
    readings: &[LaneDisplay],
    window: &mut Window,
    cx: &mut App,
) {
    let rem_scale = scale(window.rem_size());
    let total_height = f32::from(bounds.size.height) / rem_scale;
    let track = TrackGeometry::new(total_height);
    let offset = |x, y| bounds.origin + point(px(x * rem_scale), px(y * rem_scale));
    let rect = |x, y, width, height| {
        Bounds::new(
            offset(x, y),
            size(px(width * rem_scale), px(height * rem_scale)),
        )
    };
    let labels = select_labels(profile, total_height, DEFAULT_LINE_HEIGHT);
    for label in labels {
        let mut font = font.clone();
        let color = if label.is_zero {
            font.weight = FontWeight::BOLD;
            rgb(ZERO_LABEL)
        } else {
            rgb(palette::MUTED).opacity(0.8)
        };
        let run = TextRun {
            len: label.label.len(),
            font,
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(
            label.label.into(),
            px(METER_FONT_SIZE * rem_scale),
            &[run],
            None,
        );
        let _ = line.paint(
            offset(0., label.center_y - DEFAULT_LINE_HEIGHT / 2.),
            px(DEFAULT_LINE_HEIGHT * rem_scale),
            TextAlign::Right,
            Some(px((RULER_WIDTH - 2.) * rem_scale)),
            window,
            cx,
        );
    }

    let tick_y = |db| {
        let fraction = profile.db_to_fraction(db);
        (0.0 < fraction && fraction < 1.0).then(|| track.y(fraction))
    };
    let device_scale = window.scale_factor();
    let device_pixels_per_unit = rem_scale * device_scale;
    let one_device_pixel = device_pixels_per_unit.recip();
    let lane_start = RULER_WIDTH + RULER_GAP;
    let lane_origin = f32::from(offset(lane_start, 0.).x) * device_scale;
    for lane in lane_geometry(
        meter_width(outputs),
        outputs,
        lane_origin,
        device_pixels_per_unit,
    ) {
        let reading = lane.reading(readings);
        let x = lane_start + lane.x;
        let clipped = reading.is_some_and(|lane| lane.clipped);
        let clip = rgb(if clipped { CLIP_ON } else { CLIP_OFF });
        window.paint_quad(fill(rect(x, CLIP_TOP, lane.width, CLIP_HEIGHT), clip));
        if clipped {
            let notch = (lane.width - 2.)
                .clamp(1., 2.)
                .max(one_device_pixel)
                .min(lane.width);
            window.paint_quad(fill(
                rect(
                    x + (lane.width - notch) / 2.,
                    CLIP_TOP + 1.,
                    notch,
                    CLIP_HEIGHT - 2.,
                ),
                rgb(palette::BRIGHT),
            ));
        }

        let track_bounds = rect(x, track.top, lane.width, track.height);
        window.paint_quad(fill(track_bounds, rgb(TRACK_FILL)));
        let tick = |y, height, color| {
            let (y, height) = track.stripe(y, height, one_device_pixel);
            fill(rect(x, y, lane.width, height), color)
        };
        for y in profile.minor_ticks.iter().filter_map(|&db| tick_y(db)) {
            window.paint_quad(tick(y, 1., rgb(palette::BRIGHT).opacity(0.12)));
        }
        for y in profile
            .major_ticks
            .iter()
            .filter_map(|tick| tick_y(tick.db))
        {
            window.paint_quad(tick(y, 1., rgb(palette::BRIGHT).opacity(0.28)));
        }
        if profile.zero_db != 0.
            && let Some(y) = tick_y(profile.zero_db)
        {
            window.paint_quad(tick(y, 1.5, rgb(K_REFERENCE_TICK)));
        }
        let Some(reading) = reading else { continue };
        let rms = profile.db_to_fraction(reading.rms_db);
        if rms > 0. {
            let top = track.y(rms);
            let mask = ContentMask {
                bounds: rect(x, top, lane.width, track.bottom - top),
            };
            // Each segment keeps its calibrated fraction while the mask
            // reveals only the filled part of the lane.
            window.with_content_mask(Some(mask), |window| {
                for stops in profile.color_stops.windows(2) {
                    let bottom = track.y(stops[0].fraction);
                    let top = track.y(stops[1].fraction);
                    let color = linear_gradient(
                        0.,
                        linear_color_stop(rgb(stops[0].rgb), 0.),
                        linear_color_stop(rgb(stops[1].rgb), 1.),
                    );
                    window.paint_quad(fill(rect(x, top, lane.width, bottom - top), color));
                }
            });
        }
        let peak = profile.db_to_fraction(reading.peak_db);
        if peak > 0. {
            window.paint_quad(tick(track.y(peak), 1.5, rgb(palette::BRIGHT)));
        }
    }
}
