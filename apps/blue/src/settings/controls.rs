use super::{
    Settings, input,
    view::{action, checkbox, text_field},
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    controls::{self, Service, Status},
    style::{palette, unit},
};
use blue_host::mcp::{Client, edit::Permission};
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{
        ActiveTheme as _, Sizable as _, Size, button::Button, input::InputState,
        menu::DropdownMenu as _,
    },
    prelude::FluentBuilder as _,
    *,
};

pub(super) struct ControlFields {
    osc: Entity<InputState>,
    mcp: Entity<InputState>,
    /// The client whose configuration Copy Client Config writes.
    client: Client,
    /// What the last copy put on the clipboard.
    copied: Option<String>,
}

impl ControlFields {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        let [osc, mcp] = [Service::Osc, Service::Mcp].map(|service| {
            let port = service.preferred_port(cx).to_string();
            input(&port, window, cx)
        });
        Self {
            osc,
            mcp,
            client: Client::Cursor,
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
        preferred_port(&field.value())
    }
}

pub(super) fn preferred_port(text: &str) -> Option<u16> {
    let text = text.trim();
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>()
        .ok()
        .filter(|&port| port >= Service::MINIMUM_PORT)
}

impl Settings {
    pub(super) fn control_panel(&self, service: Service, wide: bool, cx: &Context<Self>) -> Div {
        let status = controls::status(service, cx);
        let running = status.port.is_some();
        let enabled = service.saved(cx).enabled;
        let field = self.controls.field(service);
        let port = self.controls.port(service, cx);
        let valid = port.is_some();
        let show_invalid = !valid && !field.read(cx).is_composing();
        let (toggle, description, warning) = match service {
            Service::Osc => (
                "Enable OSC",
                "Blue tries this inbound UDP port first. If it is already in use, it scans upward to the first available port without changing this preference.",
                "While OSC is enabled, any device on your network can start and stop playback and move the saved start position, which adds undo steps: OSC has no password. It listens for UDP on every IPv4 interface and controls the active project.",
            ),
            Service::Mcp => (
                "Enable MCP Server",
                "Blue tries this loopback port first. If it is already in use, it binds an available fallback port without changing this preference.",
                "MCP lets programs on this computer read the active project, and change, play or render it as far as you allow. Cursor, OpenCode and Antigravity configurations contain the credential. Keep them private: they work until the credential is rotated.",
            ),
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(unit(16.))
            .child(
                checkbox("settings-control-enabled", toggle, enabled).on_click(cx.listener(
                    move |this, value: &bool, _, cx| {
                        // Turning a service off leaves an unapplied port alone.
                        let port = this
                            .controls
                            .port(service, cx)
                            .filter(|&port| *value && port != service.preferred_port(cx));
                        this.controls.copied = None;
                        controls::set_enabled(service, *value, port, cx);
                        cx.notify();
                    },
                )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(6.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_end()
                            .gap(unit(8.))
                            .child(text_field(
                                "settings-control-port",
                                "Preferred Server Port",
                                field,
                                172.,
                            ))
                            .child(button(
                                "settings-control-apply-port",
                                "Apply Port",
                                valid,
                                cx,
                                move |this, cx| {
                                    if let Some(port) = this.controls.port(service, cx) {
                                        this.controls.copied = None;
                                        controls::set_port(service, port, cx);
                                    }
                                },
                            )),
                    )
                    .child(muted(description))
                    .when(show_invalid, |panel| {
                        panel.child(diagnostic(
                            "settings-control-invalid-port",
                            format!(
                                "Enter a whole port number from {} through 65535.",
                                Service::MINIMUM_PORT
                            ),
                        ))
                    }),
            )
            .child(service_status(service, status, enabled, cx))
            .child(match service {
                Service::Osc => osc_messages(wide, cx),
                Service::Mcp => self
                    .mcp_clients(running, enabled, cx)
                    .child(permissions(running, cx)),
            })
            .child(div().text_color(rgb(palette::WARNING)).child(warning))
    }

    fn mcp_clients(&self, running: bool, enabled: bool, cx: &Context<Self>) -> Div {
        let status = controls::status(Service::Mcp, cx);
        let retry = status.locked || (enabled && status.key_saved == Some(false));
        let client = self.controls.client;
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .child(heading("Credentials and Client Configuration"))
            .child(muted(
                "The credential is kept in the system credential store, never in Blue’s settings. Rotating it refuses the old one at once, so clients need the new one.",
            ))
            .when_some(status.key_saved, |panel, saved| {
                panel.child(
                    div()
                        .id("settings-key-storage")
                        .role(accesskit::Role::Status)
                        .when(!saved, |line| line.text_color(rgb(palette::WARNING)))
                        .child(if saved {
                            "Saved in the system credential store."
                        } else {
                            "The system credential store could not be read or written. This key lasts until Blue quits."
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(unit(8.))
                    .child(button(
                        "settings-copy-key",
                        "Copy Credential",
                        running,
                        cx,
                        |this, cx| {
                            this.controls.copied = controls::copy_key(cx)
                                .then(|| "Bearer credential copied to clipboard.".into());
                        },
                    ))
                    .child(button(
                        "settings-rotate-key",
                        "Rotate Credential",
                        !status.loading,
                        cx,
                        |this, cx| {
                            this.controls.copied = None;
                            controls::rotate(cx);
                        },
                    ))
                    .when(retry, |row| {
                        row.child(button(
                            "settings-retry-key",
                            "Retry",
                            !status.loading,
                            cx,
                            |this, cx| {
                                this.controls.copied = None;
                                controls::retry(cx);
                            },
                        ))
                    }),
            )
            .child(client_select(client, cx))
            .child(muted(client_text(client).1))
            .child(div().flex().child(button(
                "settings-copy-config",
                "Copy Client Config",
                running,
                cx,
                move |this, cx| {
                    let label = client_text(client).0;
                    this.controls.copied = controls::copy_config(client, cx)
                        .then(|| format!("Copied {label} configuration to clipboard."));
                },
            )))
            .when_some(self.controls.copied.clone(), |panel, copied| {
                panel.child(
                    div()
                        .id("settings-copied")
                        .debug_selector(|| "settings-copied".into())
                        .role(accesskit::Role::Status)
                        .child(copied),
                )
            })
    }
}

/// What clients may do with the active project until MCP stops.
fn permissions(running: bool, cx: &Context<Settings>) -> Div {
    let allowed = controls::permission::allowed(cx);
    let target = running && controls::has_target(cx);
    div()
        .flex()
        .flex_col()
        .gap(unit(8.))
        .child(heading("Permissions for the Active Project"))
        .child(muted(
            "Blue asks when a client first needs one. They are never saved: they end when MCP stops, another project becomes active or Blue closes.",
        ))
        .children(
            [
                (Permission::Edit, "settings-mcp-edit", "Edit project"),
                (
                    Permission::Playback,
                    "settings-mcp-playback",
                    "Control playback",
                ),
                (Permission::Render, "settings-mcp-render", "Render to disk"),
            ]
            .map(|(permission, id, name)| {
                let on = allowed[permission as usize];
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(8.))
                    .child(format!(
                        "{name}: {}",
                        if on {
                            "allowed until MCP stops"
                        } else {
                            "asks first"
                        }
                    ))
                    .child(button(
                        id,
                        if on { "Withdraw" } else { "Allow" },
                        on || target,
                        cx,
                        move |_, cx| controls::permission::set(permission, !on, cx),
                    ))
            }),
        )
        .child(
            div()
                .text_color(rgb(palette::WARNING))
                .child(controls::RUN_WARNING),
        )
}

fn client_select(client: Client, cx: &Context<Settings>) -> Div {
    let owner = cx.weak_entity();
    let selected = client_text(client).0;
    let select = Button::new("settings-client-target")
        .with_size(Size::Small)
        .outline()
        .blue_label(selected)
        .accessibility_label(format!("Client Target, {selected}"))
        .dropdown_caret(true)
        .w(unit(260.))
        .h(unit(30.))
        .px(unit(10.))
        .blue_text(TextRole::Body)
        .bg(rgb(palette::CANVAS))
        .border_color(rgb(palette::SURFACE_EDGE))
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            Client::ALL.into_iter().fold(menu, |menu, choice| {
                let owner = owner.clone();
                menu.item(crate::style::popup::item(client_text(choice).0).on_click(
                    move |_, _, cx| {
                        let _ = owner.update(cx, |settings, cx| {
                            settings.choose_client(choice, cx);
                        });
                    },
                ))
            })
        });
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(unit(4.))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette::MUTED))
                .child("Client Target"),
        )
        .child(
            div()
                .debug_selector(|| "settings-client-target".into())
                .child(select),
        )
}

/// Electron's label and description.
fn client_text(client: Client) -> (&'static str, &'static str) {
    match client {
        Client::Cursor => (
            "Cursor",
            "Copies Cursor mcpServers JSON with the active loopback URL and Bearer header.",
        ),
        Client::VsCode => (
            "VS Code",
            "Copies VS Code mcp.json using a password prompt input without embedding the raw token.",
        ),
        Client::Codex => (
            "Codex CLI / ChatGPT Desktop",
            "In ChatGPT Desktop, open Settings → MCP servers → Add server. Choose Streamable HTTP, use the endpoint above, and set the Authorization header to Bearer followed by a space and the value from Copy Credential. Save and restart ChatGPT. For Codex CLI, copy the TOML and set BLUE_MCP_TOKEN.",
        ),
        Client::OpenCode => (
            "OpenCode",
            "Add the snippet to your private ~/.config/opencode/opencode.json. It contains the credential and uses mcp.servers for OpenCode 2.x. For 1.x, put blue directly under mcp.",
        ),
        Client::Antigravity => (
            "Google Antigravity",
            "Add the snippet to your private mcp_config.json. In the app, find it under Customizations → Installed → MCP Servers → Copy Config File Path. In the IDE, use MCP Servers → Manage MCP Servers → View raw config.",
        ),
    }
}

impl Settings {
    pub(super) fn choose_client(&mut self, client: Client, cx: &mut Context<Self>) {
        self.controls.client = client;
        self.controls.copied = None;
        cx.notify();
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    cx: &Context<Settings>,
    act: impl Fn(&mut Settings, &mut Context<Settings>) + 'static,
) -> AnyElement {
    action(id, label, false, enabled)
        .when(enabled, |button| {
            button.on_click(cx.listener(move |this, _, _, cx| {
                act(this, cx);
                cx.notify();
            }))
        })
        .a11y_disabled(!enabled)
        .into_any_element()
}

fn service_status(service: Service, status: Status, enabled: bool, cx: &App) -> Div {
    let (phase, color) = match (status.port, status.error.is_some()) {
        (Some(_), _) => ("Listening", palette::SYNTAX_VALID),
        (None, true) => ("Error", palette::DANGER),
        (None, false) if enabled && status.loading => ("Starting", palette::PRIMARY),
        (None, false) => ("Stopped", palette::PRIMARY),
    };
    let preferred = service.preferred_port(cx);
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
                Service::Osc => format!("UDP port {port}"),
                Service::Mcp => format!("http://127.0.0.1:{port}/mcp"),
            };
            card.child(div().text_color(rgb(palette::MUTED)).child(endpoint))
                .when(port != preferred, |card| {
                    let warning = match service {
                        Service::Osc => format!(
                            "Port {preferred} was busy. Senders must use port {port}."
                        ),
                        Service::Mcp => format!(
                            "Port {preferred} is held by another program. Clients still set up for it may be sending that program your access key. Rotate the credential, then copy the configuration again."
                        ),
                    };
                    card.child(
                        div()
                            .id("settings-control-fallback")
                            .debug_selector(|| "settings-control-fallback".into())
                            .text_color(rgb(palette::WARNING))
                            .child(warning),
                    )
                })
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
        .blue_text(TextRole::Title3)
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
