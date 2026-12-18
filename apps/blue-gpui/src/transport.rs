//! Workbench transport. Read from the same document projection as the ruler.
//! A cue changes the render range. Follow changes only this window's viewport.
use super::{Command, Playback, Preview, Workbench, control};
use blue_data::project::Transport;
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable,
        button::ButtonVariants,
        menu::{PopupMenu, PopupMenuItem},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};

const NAV_WIDTH: f32 = 38.;
const RANGE_WIDTH: f32 = 52.;

#[derive(Clone, Copy, PartialEq)]
enum Cue {
    Previous,
    Next,
    Rewind,
    Follow,
    Loop,
}

impl Cue {
    const NAVIGATION: [Self; 3] = [Self::Previous, Self::Next, Self::Rewind];
    const MODES: [Self; 2] = [Self::Follow, Self::Loop];

    fn button(self) -> (&'static str, &'static str, IconName) {
        match self {
            Self::Previous => ("blue-previous", "Previous marker", IconName::SkipBack),
            Self::Next => ("blue-next", "Next marker", IconName::SkipForward),
            Self::Rewind => ("blue-rewind", "Rewind to start", IconName::Rewind),
            Self::Follow => ("blue-follow", "Follow playback", IconName::LocateFixed),
            Self::Loop => ("blue-loop", "Loop playback", IconName::Repeat2),
        }
    }

    fn selected(self, p: &Preview) -> bool {
        match self {
            Self::Follow => p.follow,
            Self::Loop => p.transport.as_ref().is_some_and(|t| t.patch.range.looping),
            _ => false,
        }
    }

    fn enabled(self, p: &Preview, cx: &App) -> bool {
        let Some(t) = &p.transport else { return false };
        if self == Self::Follow {
            return p.history.is_some();
        }
        p.can_set_range(cx)
            && match self {
                Self::Previous => t.previous_marker().is_some(),
                Self::Next => t.next_marker().is_some(),
                Self::Rewind => t.patch.range.start != 0. || t.patch.range.end >= 0.,
                _ => true,
            }
    }
}

impl Workbench {
    pub(super) fn toggle_follow(&mut self, cx: &mut Context<Self>) {
        if let Playback::Project(project) = &self.playback
            && Cue::Follow.enabled(project.read(cx), cx)
        {
            project.update(cx, |p, cx| {
                p.follow = !p.follow;
                cx.notify();
            });
        }
    }

    fn cue(&mut self, cue: Cue, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let p = project.read(cx);
        let Some(t) = &p.transport else { return };
        if !cue.enabled(p, cx) {
            return;
        }
        let mut patch = t.patch.clone();
        let label = match cue {
            Cue::Follow => return self.toggle_follow(cx),
            Cue::Loop => {
                patch.range.looping = !patch.range.looping;
                "Toggle loop playback"
            }
            Cue::Rewind => {
                patch.range.start = 0.;
                patch.range.end = -1.;
                "Rewind to start"
            }
            Cue::Previous | Cue::Next => {
                let (Some(start), label) = (match cue {
                    Cue::Previous => (t.previous_marker(), "Move to previous marker"),
                    _ => (t.next_marker(), "Move to next marker"),
                }) else {
                    return;
                };
                patch.range.start = start;
                if patch.range.end <= start {
                    patch.range.end = -1.;
                }
                label
            }
        };
        self.project_command(Command::Transport(&patch, label), window, cx);
    }

    pub(super) fn transport_menu(
        &self,
        mut menu: PopupMenu,
        cx: &App,
        shell: &WeakEntity<Self>,
        width: f32,
    ) -> PopupMenu {
        let Playback::Project(project) = &self.playback else {
            return menu;
        };
        let p = project.read(cx);
        let Some(t) = &p.transport else { return menu };
        if width < RANGE_WIDTH {
            menu = menu.separator();
            for line in details(t, self.player.read(cx).elapsed()) {
                menu = menu.item(PopupMenuItem::label(line));
            }
        }
        if p.history.is_none() || width >= NAV_WIDTH {
            return menu;
        }
        menu = menu.separator();
        for cue in Cue::NAVIGATION.into_iter().chain(Cue::MODES) {
            let (_, name, _) = cue.button();
            let shell = shell.clone();
            menu = menu.item(
                PopupMenuItem::new(name)
                    .checked(cue.selected(p))
                    .disabled(!cue.enabled(p, cx))
                    .on_click(move |_, window, cx| {
                        _ = shell.update(cx, |s, cx| s.cue(cue, window, cx));
                    }),
            );
        }
        menu.separator()
    }

    fn cue_button(cue: Cue, p: &Preview, cx: &Context<Self>) -> Div {
        let (id, name, icon) = cue.button();
        let selected = cue.selected(p);
        let tip = if cue == Cue::Follow {
            if cfg!(target_os = "macos") {
                "Follow playback (⌘⇧F)"
            } else {
                "Follow playback (Ctrl+Shift+F)"
            }
        } else if p.pending(cx) {
            "Apply or discard your draft first"
        } else {
            name
        };
        div().debug_selector(move || id.into()).child(
            control(name, icon)
                .when(!selected, |b| b.ghost())
                .when(selected, |b| b.info())
                .disabled(!cue.enabled(p, cx))
                .tooltip(tip)
                .on_click(cx.listener(move |s, _, window, cx| s.cue(cue, window, cx))),
        )
    }

    pub(super) fn audio_controls(&self, width: f32, compact: bool, cx: &Context<Self>) -> Div {
        let p = match &self.playback {
            Playback::Project(preview) => Some(preview.read(cx)),
            _ => None,
        };
        let t = p.and_then(|p| p.transport.as_ref());
        let nav = p.filter(|p| p.history.is_some() && width >= NAV_WIDTH);
        let player = self.player.read(cx);
        let active = player.active();
        let split = p.is_some_and(|p| p.history.is_some()) && width >= 16.;
        let stopping = active && !split;
        let blocked = matches!(self.playback, Playback::SourceOnly(_))
            || p.is_some_and(|p| p.csd.is_none() && !p.java_enabled());
        let play = if stopping {
            "Stop playback"
        } else if p.is_some_and(Preview::java_enabled) {
            "Run Java and play"
        } else if p.is_some() {
            "Play project"
        } else {
            "Play CSD"
        };
        let tip = if blocked {
            "Open a playable CSD or Blue project"
        } else if !stopping && p.is_some_and(Preview::java_enabled) {
            "Play runs Java scripts with your permissions"
        } else if cfg!(target_os = "macos") {
            "Play or stop (⌘R)"
        } else {
            "Play or stop (Ctrl+R)"
        };
        let show_clock = width >= 21.;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when_some(nav, |el, p| {
                el.children(Cue::NAVIGATION.map(|c| Self::cue_button(c, p, cx)))
            })
            .child(
                div().debug_selector(|| "blue-play".into()).child(
                    control(
                        play,
                        if stopping {
                            IconName::Square
                        } else {
                            IconName::Play
                        },
                    )
                    .when(stopping, |b| b.danger())
                    .when(!stopping, |b| b.success())
                    .when(!compact && t.is_none(), |b| b.label(play))
                    .disabled(!stopping && (blocked || active))
                    .tooltip(tip)
                    .on_click(cx.listener(move |s, _, window, cx| {
                        if stopping == s.player.read(cx).active() {
                            s.toggle_csd(window, cx);
                        }
                    })),
                ),
            )
            .when(split, |el| {
                el.child(
                    div().debug_selector(|| "blue-stop".into()).child(
                        control("Stop playback", IconName::Square)
                            .disabled(!active)
                            .when(active, |b| b.danger())
                            .on_click(cx.listener(|s, _, window, cx| {
                                if s.player.read(cx).active() {
                                    s.toggle_csd(window, cx)
                                }
                            })),
                    ),
                )
            })
            .when_some(nav, |el, p| {
                el.children(Cue::MODES.map(|c| Self::cue_button(c, p, cx)))
            })
            .when_some(t.filter(|_| show_clock), |el, t| {
                el.child(display(t, player.elapsed(), width >= RANGE_WIDTH, active))
            })
            .when(!compact || (width >= NAV_WIDTH && t.is_some()), |el| {
                let status = if blocked {
                    "Unavailable".into()
                } else if player.failed {
                    "Failed".into()
                } else {
                    player.status()
                };
                el.child(
                    control(
                        "Show engine output",
                        if player.failed {
                            IconName::TriangleAlert
                        } else {
                            IconName::SquareTerminal
                        },
                    )
                    .ghost()
                    .when(player.failed, |b| b.danger())
                    .when(t.is_none(), |b| b.label(status.clone()))
                    .tooltip(format!("Output · {status}"))
                    .on_click(cx.listener(|s, _, window, cx| s.show_output(window, cx))),
                )
            })
    }
}

fn beats(value: f64) -> String {
    if !value.is_finite() || value < 0. {
        "—".into()
    } else if value >= 100_000. {
        format!("{value:.2e}")
    } else {
        format!("{value:.2}")
    }
}

pub(super) fn clock(seconds: f64) -> String {
    let ms = (seconds * 1000.).round();
    if !ms.is_finite() || ms < 0. || ms >= u64::MAX as f64 {
        return "—".into();
    }
    let ms = ms as u64;
    format!("{}:{:02}.{:03}", ms / 60_000, (ms / 1000) % 60, ms % 1000)
}

pub(super) fn position(t: &Transport, elapsed: Option<f64>) -> (String, String) {
    let start = t.patch.range.start;
    let seconds = t.seconds_at(start) + elapsed.unwrap_or(0.);
    let beat = elapsed.map_or(start, |e| t.playhead(e));
    (beats(beat), clock(seconds))
}

fn selection(t: &Transport) -> [(&'static str, f64); 3] {
    let r = t.patch.range;
    let end = if r.end > r.start { r.end } else { -1. };
    [("START", r.start), ("END", end), ("LENGTH", end - r.start)]
}

// The overflow menu and readout tooltip retain coordinates that would be
// indistinguishable in a short display, even on very long scores.
pub(super) fn details(t: &Transport, elapsed: Option<f64>) -> Vec<String> {
    let beat = elapsed.map_or(t.patch.range.start, |e| t.playhead(e));
    let mut lines = vec![format!("Beat {beat}"), position(t, elapsed).1];
    for (label, value) in selection(t) {
        let text = if value < 0. {
            "—".into()
        } else {
            value.to_string()
        };
        lines.push(format!("{label}  {text}"));
    }
    lines
}

fn display(
    t: &Transport,
    elapsed: Option<f64>,
    show_range: bool,
    active: bool,
) -> impl IntoElement + use<> {
    let (beat, time) = position(t, elapsed);
    let tip = details(t, elapsed).join("\n");
    div()
        .id("transport-time")
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .debug_selector(|| "blue-time".into())
        .flex()
        .items_center()
        .ml_1()
        .px_2()
        .h(rems(3.))
        .rounded(rems(0.375))
        .bg(rgb(0x0a1225))
        .border_1()
        .border_color(rgb(0x304467))
        .text_size(rems(0.8125))
        .child(
            div()
                .flex()
                .flex_col()
                .w(rems(7.))
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_1()
                        .child(
                            div()
                                .text_size(rems(1.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if active { rgb(0x56edaf) } else { rgb(0x92daff) })
                                .child(beat),
                        )
                        .child(
                            div()
                                .text_size(rems(0.6875))
                                .text_color(rgb(0x98b1d1))
                                .child("beats"),
                        ),
                )
                .child(div().truncate().text_color(rgb(0xd2def3)).child(time)),
        )
        .when(show_range, |el| {
            el.child(
                div()
                    .flex()
                    .border_l_1()
                    .border_color(rgb(0x304467))
                    .debug_selector(|| "blue-range".into())
                    .children(selection(t).map(|(name, value)| {
                        div()
                            .w(rems(4.25))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_size(rems(0.68))
                                    .text_color(rgb(0x98b1d1))
                                    .child(name),
                            )
                            .child(div().font_weight(FontWeight::MEDIUM).child(beats(value)))
                    })),
            )
        })
}
