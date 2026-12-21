use super::{
    Settings, input,
    view::{action, text_field},
};
use crate::{
    controls::{self, Service, Status},
    style::{palette, unit},
};
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{ActiveTheme as _, input::InputState},
    prelude::FluentBuilder as _,
    *,
};

#[derive(Clone, Copy)]
struct ControlPorts {
    osc: u16,
    mcp: u16,
}

impl Global for ControlPorts {}

impl Default for ControlPorts {
    fn default() -> Self {
        Self {
            osc: 8000,
            mcp: 8765,
        }
    }
}

pub(super) struct ControlFields {
    osc: Entity<InputState>,
    mcp: Entity<InputState>,
    copied: Option<bool>,
}

impl ControlFields {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        let ports = cx.try_global::<ControlPorts>().copied().unwrap_or_default();
        Self {
            osc: input(&ports.osc.to_string(), window, cx),
            mcp: input(&ports.mcp.to_string(), window, cx),
            copied: None,
        }
    }

    pub(super) fn inputs(&self) -> [&Entity<InputState>; 2] {
        [&self.osc, &self.mcp]
    }

    pub(super) fn field(&self, service: Service) -> &Entity<InputState> {
        match service {
            Service::Osc => &self.osc,
            Service::Mcp => &self.mcp,
        }
    }

    fn port(&self, service: Service, cx: &App) -> Option<u16> {
        let field = self.field(service).read(cx);
        if field.is_composing() {
            return None;
        }
        preferred_port(service, &field.value())
    }
}

fn minimum_port(service: Service) -> u16 {
    match service {
        Service::Osc => 1,
        Service::Mcp => 1024,
    }
}

pub(super) fn preferred_port(service: Service, text: &str) -> Option<u16> {
    let text = text.trim();
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>()
        .ok()
        .filter(|&port| port >= minimum_port(service))
}

impl Settings {
    fn start_control(&mut self, service: Service, cx: &mut Context<Self>) {
        let Some(port) = self.controls.port(service, cx) else {
            return;
        };
        let mut ports = cx.try_global::<ControlPorts>().copied().unwrap_or_default();
        if controls::status(service, cx).port.is_some() {
            if service == Service::Osc && controls::restart_osc(port, cx) {
                ports.osc = port;
                cx.set_global(ports);
            }
            cx.notify();
            return;
        }
        match service {
            Service::Osc => ports.osc = port,
            Service::Mcp => {
                ports.mcp = port;
                self.controls.copied = None;
            }
        }
        cx.set_global(ports);
        controls::start(service, port, cx);
        cx.notify();
    }

    pub(super) fn control_panel(&self, service: Service, wide: bool, cx: &Context<Self>) -> Div {
        let status = controls::status(service, cx);
        let running = status.port.is_some();
        let field = self.controls.field(service);
        let valid = self.controls.port(service, cx).is_some();
        let show_invalid = !valid && !field.read(cx).is_composing();
        let can_start = valid && (!running || service == Service::Osc);
        let start_label = if running && service == Service::Osc {
            "Restart"
        } else {
            "Start"
        };
        let port_help = match service {
            Service::Osc => "Use Start or Restart to apply the port for this session.",
            Service::Mcp => {
                "Start and Stop take effect immediately for this app session. The port is used at the next Start."
            }
        };
        let osc_preferred = cx.try_global::<ControlPorts>().map(|ports| ports.osc);
        let note = match service {
            Service::Osc => {
                "OSC listens for local UDP messages. If the port is busy, Blue tries a higher port."
            }
            Service::Mcp => {
                "MCP reads the selected project’s summary and score object metadata. Clients connect with a bearer credential."
            }
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(unit(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(6.))
                    .child(text_field(
                        "settings-control-port",
                        "Preferred Server Port",
                        field,
                        172.,
                    ))
                    .child(muted(note))
                    .when(show_invalid, |panel| {
                        panel.child(diagnostic(
                            "settings-control-invalid-port",
                            format!(
                                "Enter a whole port number from {} through 65535.",
                                minimum_port(service)
                            ),
                        ))
                    }),
            )
            .child(
                service_status(service, status, osc_preferred).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(8.))
                        .child(muted("Open an editable project before starting. Switching projects stops the service."))
                        .child(muted(port_help))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(unit(8.))
                                .child(
                                    action("settings-control-start", start_label, true, can_start)
                                        .when(can_start, |button| {
                                            button.on_click(cx.listener(move |this, _, _, cx| {
                                                this.start_control(service, cx);
                                            }))
                                        })
                                        .a11y_disabled(!can_start),
                                )
                                .child(
                                    action("settings-control-stop", "Stop", false, running)
                                        .when(running, |button| {
                                            button.on_click(cx.listener(move |this, _, _, cx| {
                                                controls::stop(service, cx);
                                                if service == Service::Mcp {
                                                    this.controls.copied = None;
                                                }
                                                cx.notify();
                                            }))
                                        })
                                        .a11y_disabled(!running),
                                ),
                        ),
                ),
            )
            .child(match service {
                Service::Osc => osc_messages(wide, cx),
                Service::Mcp => self.mcp_credentials(running, cx),
            })
    }

    fn mcp_credentials(&self, running: bool, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .child(heading("Credentials"))
            .child(muted(
                "Copy the session-only credential to connect a client. Keep it private. Stop and start MCP to create a new credential.",
            ))
            .child(
                div().flex().child(
                    action("settings-copy-credential", "Copy Credential", false, running)
                        .when(running, |button| {
                            button.on_click(cx.listener(|this, _, _, cx| {
                                this.controls.copied = Some(controls::copy_credential(cx));
                                cx.notify();
                            }))
                        })
                        .a11y_disabled(!running),
                ),
            )
            .when_some(self.controls.copied.filter(|_| running), |panel, copied| {
                if copied {
                    panel.child(
                        div()
                            .id("settings-credential-copied")
                            .role(accesskit::Role::Status)
                            .child("Credential copied to clipboard."),
                    )
                } else {
                    panel.child(diagnostic(
                        "settings-credential-unavailable",
                        "Could not copy the MCP credential.".into(),
                    ))
                }
            })
    }
}

fn service_status(service: Service, status: Status, osc_preferred: Option<u16>) -> Div {
    let (phase, color) = match (status.port, status.error.is_some()) {
        (Some(_), _) => ("Listening", palette::SYNTAX_VALID),
        (None, true) => ("Error", palette::DANGER),
        (None, false) => ("Stopped", palette::PRIMARY),
    };
    div()
        .flex()
        .flex_col()
        .gap(unit(10.))
        .p(unit(16.))
        .rounded(unit(6.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::SURFACE))
        .child(
            div()
                .id("settings-control-status")
                .debug_selector(|| "settings-control-status".into())
                .role(accesskit::Role::Status)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(unit(8.))
                .child(
                    div()
                        .rounded(unit(12.))
                        .bg(rgb(color).opacity(0.15))
                        .text_color(rgb(color))
                        .px(unit(8.))
                        .child(phase),
                )
                .when_some(status.port, |row, port| {
                    row.child(format!("Active port {port}"))
                }),
        )
        .when_some(status.port, |card, port| {
            let endpoint = match service {
                Service::Osc => format!("UDP 127.0.0.1:{port}"),
                Service::Mcp => format!("http://127.0.0.1:{port}/mcp"),
            };
            card.child(div().text_color(rgb(palette::MUTED)).child(endpoint))
                .when_some(
                    osc_preferred.filter(|&preferred| service == Service::Osc && preferred != port),
                    |card, preferred| {
                        card.child(
                            div()
                                .text_color(rgb(palette::WARNING))
                                .child(format!("Preferred port {preferred} was busy.")),
                        )
                    },
                )
        })
        .when_some(status.error, |card, error| {
            card.child(diagnostic("settings-control-error", error))
        })
}

fn osc_messages(wide: bool, cx: &App) -> Div {
    let font = cx.theme().mono_font_family.clone();
    let mut table = div()
        .rounded(unit(6.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .overflow_hidden()
        .when(wide, |table| {
            table.child(
                osc_row(wide)
                    .bg(rgb(palette::SURFACE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette::MUTED))
                    .child(div().w(unit(170.)).child("Message"))
                    .child("Description"),
            )
        });
    for (category, messages) in OSC_MESSAGES {
        table = table.child(
            osc_row(wide)
                .bg(rgb(palette::PANEL_HEADER))
                .font_weight(FontWeight::SEMIBOLD)
                .child(category),
        );
        for &(address, description) in messages {
            table = table.child(
                osc_row(wide)
                    .child(
                        div()
                            .when(wide, |label| label.w(unit(170.)).flex_none())
                            .font_family(font.clone())
                            .child(address),
                    )
                    .child(
                        muted(description)
                            .min_w_0()
                            .when(wide, |label| label.flex_1()),
                    ),
            );
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(unit(8.))
        .child(heading("Supported OSC Messages"))
        .child(muted(
            "Addresses match by prefix. Message arguments and bundle times are ignored.",
        ))
        .child(table)
}

fn osc_row(wide: bool) -> Div {
    div()
        .flex()
        .when(wide, |row| row.gap(unit(10.)))
        .when(!wide, |row| row.flex_col().gap(unit(2.)))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .px(unit(12.))
        .py(unit(6.))
}

type OscMessages = (&'static str, &'static [(&'static str, &'static str)]);

const OSC_MESSAGES: [OscMessages; 2] = [
    (
        "Score",
        &[
            ("/score/play", "Start or join Score playback."),
            ("/score/stop", "Stop score playback."),
            ("/score/rewind", "Move the playhead to the beginning."),
            ("/score/markerNext", "Move to the next marker."),
            ("/score/markerPrevious", "Move to the previous marker."),
        ],
    ),
    (
        "Blue Live",
        &[
            ("/blueLive/onOff", "Toggle Project Audio."),
            (
                "/blueLive/allNotesOff",
                "Release notes in the active Blue Live session.",
            ),
        ],
    ),
];

fn heading(text: &'static str) -> Stateful<Div> {
    div()
        .id(text)
        .role(accesskit::Role::Heading)
        .aria_level(2)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(unit(15.))
        .line_height(unit(20.))
        .text_color(rgb(palette::EMPHASIS))
        .child(text)
}

fn muted(text: &'static str) -> Div {
    div().text_color(rgb(palette::MUTED)).child(text)
}

fn diagnostic(id: &'static str, text: String) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(accesskit::Role::Alert)
        .text_color(rgb(palette::DANGER))
        .child(text)
}
