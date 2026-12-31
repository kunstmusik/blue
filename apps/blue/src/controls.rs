//! Application-wide OSC and MCP servers. Each command and request goes to the
//! project that is active when it arrives.
use crate::settings::{self, Control};
use crate::workbench::Workbench;
use blue_host::{mcp, mcp::inspect, osc};
use gpui_kit::{component::WindowExt, *};
use std::{rc::Rc, time::Duration};

mod key;
pub(crate) mod permission;
#[cfg(test)]
pub(crate) use key::{FakeStore, Keys};

/// Said where a client may both edit a project and run it.
pub(crate) const RUN_WARNING: &str = "A client that may edit and play or render can place code in an instrument and run it. Csound code can write files and start commands.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Service {
    Osc,
    Mcp,
}

impl Service {
    pub(crate) fn usual_port(self) -> u16 {
        match self {
            Self::Osc => 8000,
            Self::Mcp => 8765,
        }
    }

    /// Ports below this need privileges.
    pub(crate) const MINIMUM_PORT: u16 = 1024;

    pub(crate) fn saved(self, cx: &App) -> Control {
        let all = settings::current(cx);
        match self {
            Self::Osc => all.osc,
            Self::Mcp => all.mcp,
        }
    }

    pub(crate) fn preferred_port(self, cx: &App) -> u16 {
        match self.saved(cx).port {
            port if port >= Self::MINIMUM_PORT => port,
            _ => self.usual_port(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Status {
    pub port: Option<u16>,
    pub error: Option<String>,
    /// The credential store is being read or written.
    pub loading: bool,
    /// A saved access key cannot be read.
    pub locked: bool,
    /// Whether the access key outlives this session, once there is one.
    pub key_saved: Option<bool>,
}

#[derive(Clone)]
struct Target {
    owner: WeakEntity<Workbench>,
    main: AnyWindowHandle,
    source: AnyWindowHandle,
}

#[derive(Default)]
struct Services {
    stopping: bool,
    target: Option<Target>,
    monitor: Option<Rc<()>>,
    osc: Option<osc::Server>,
    mcp: Option<mcp::Server>,
    #[cfg(test)]
    osc_received: usize,
    osc_error: Option<String>,
    mcp_error: Option<String>,
    /// The key of this session and whether the store holds it.
    key: Option<(String, bool)>,
    key_locked: bool,
    key_busy: bool,
    /// A rotated key could neither be removed nor marked as refused.
    old_may_return: bool,
    compiling: bool,
    permissions: permission::Permissions,
    /// Projects that a client has edited in this server run.
    edited: std::collections::HashSet<String>,
}
impl Global for Services {}

/// Revoke admission immediately. MCP joins its worker threads on drop.
pub(crate) fn shutdown(cx: &mut App) -> Task<()> {
    let services = cx.default_global::<Services>();
    services.stopping = true;
    services.key_busy = false;
    services.target = None;
    services.monitor = None;
    services.osc = None;
    let server = services.mcp.take();
    permission::new_run(cx);
    cx.background_executor().spawn(async move { drop(server) })
}

/// Start the servers that are saved as enabled. Failures show in Settings.
pub(crate) fn start_saved(cx: &mut App) {
    for service in [Service::Osc, Service::Mcp] {
        if service.saved(cx).enabled {
            start(service, service.preferred_port(cx), cx);
        }
    }
}

pub(crate) fn has_target(cx: &App) -> bool {
    cx.try_global::<Services>()
        .is_some_and(|services| services.target.is_some())
}

pub(crate) fn targets_window(window: AnyWindowHandle, cx: &App) -> bool {
    cx.try_global::<Services>()
        .and_then(|services| services.target.as_ref())
        .is_some_and(|target| target.main == window)
}

pub(crate) fn select(
    owner: WeakEntity<Workbench>,
    main: AnyWindowHandle,
    source: AnyWindowHandle,
    cx: &mut App,
) {
    let services = cx.default_global::<Services>();
    let unchanged = services
        .target
        .as_ref()
        .is_some_and(|target| target.owner == owner && target.source == source);
    if !unchanged {
        set_target(
            Some(Target {
                owner,
                main,
                source,
            }),
            cx,
        );
    }
}

/// No project is active.
pub(crate) fn deselect(cx: &mut App) {
    if has_target(cx) {
        set_target(None, cx);
    }
}

fn set_target(target: Option<Target>, cx: &mut App) {
    let services = cx.default_global::<Services>();
    let owner = |target: &Option<Target>| target.as_ref().map(|target| target.owner.entity_id());
    let replaced = owner(&services.target) != owner(&target);
    services.target = target;
    // Input that arrived for the previous project must not reach the next.
    if let Some(osc) = &services.osc {
        osc.discard_pending();
    }
    if replaced {
        permission::end(cx);
    }
}

pub(crate) fn retire(id: EntityId, cx: &mut App) {
    if cx
        .try_global::<Services>()
        .and_then(|s| s.target.as_ref())
        .is_some_and(|target| target.owner.entity_id() == id)
    {
        deselect(cx);
    }
}

pub(crate) fn status(service: Service, cx: &App) -> Status {
    let Some(s) = cx.try_global::<Services>() else {
        return Status::default();
    };
    match service {
        Service::Osc => Status {
            port: s.osc.as_ref().map(osc::Server::port),
            error: s.osc_error.clone(),
            ..Status::default()
        },
        Service::Mcp => Status {
            port: s.mcp.as_ref().map(mcp::Server::port),
            error: match (&s.mcp_error, s.old_may_return) {
                (error, false) => error.clone(),
                (None, true) => Some(OLD_MAY_RETURN.into()),
                (Some(error), true) => Some(format!("{error} {OLD_MAY_RETURN}")),
            },
            loading: s.key_busy,
            locked: s.key_locked,
            key_saved: s.key.as_ref().map(|(_, saved)| *saved),
        },
    }
}

const OLD_MAY_RETURN: &str = "The old key could not be removed or marked as refused. It may be accepted again after a restart.";

fn report(service: Service, error: String, cx: &mut App) {
    let services = cx.default_global::<Services>();
    match service {
        Service::Osc => services.osc_error = Some(error),
        Service::Mcp => services.mcp_error = Some(error),
    }
    cx.refresh_windows();
}

/// Save the setting and apply it at once.
pub(crate) fn set_enabled(service: Service, enabled: bool, port: Option<u16>, cx: &mut App) {
    let saved = settings::save_control(
        |all| {
            let control = match service {
                Service::Osc => &mut all.osc,
                Service::Mcp => &mut all.mcp,
            };
            control.enabled = enabled;
            if let Some(port) = port {
                control.port = port;
            }
        },
        cx,
    );
    if enabled {
        start(service, service.preferred_port(cx), cx);
    } else {
        stop(service, cx);
    }
    if let Err(error) = saved {
        report(service, error, cx);
    }
    cx.refresh_windows();
}

/// Save the preferred port and move a running server to it.
pub(crate) fn set_port(service: Service, port: u16, cx: &mut App) {
    let enabled = service.saved(cx).enabled;
    let saved = settings::save_control(
        |all| match service {
            Service::Osc => all.osc.port = port,
            Service::Mcp => all.mcp.port = port,
        },
        cx,
    );
    if enabled {
        restart(service, port, cx);
    }
    if let Err(error) = saved {
        report(service, error, cx);
    }
    cx.refresh_windows();
}

pub(crate) fn start(service: Service, preferred: u16, cx: &mut App) {
    let s = cx.default_global::<Services>();
    if s.stopping {
        return;
    }
    match service {
        Service::Osc if s.osc.is_none() => match osc::Server::start(preferred) {
            Ok(server) => {
                s.osc = Some(server);
                s.osc_error = None;
            }
            Err(error) => s.osc_error = Some(error),
        },
        // A locked key waits for Retry or Rotate, and keeps its error.
        Service::Mcp if s.mcp.is_none() && !s.key_locked => {
            s.mcp_error = None;
            if let Some((key, _)) = &s.key {
                match mcp::Server::start(preferred, key) {
                    Ok(server) => s.mcp = Some(server),
                    Err(error) => s.mcp_error = Some(error),
                }
            } else if !s.key_busy {
                s.key_busy = true;
                cx.spawn(async move |cx| {
                    let found = key::provision(None, cx).await;
                    cx.update(|cx| install(found, cx));
                })
                .detach();
            }
        }
        _ => return,
    }
    watch(cx);
    cx.refresh_windows();
}

/// The credential store has answered.
fn install(found: key::Provision, cx: &mut App) {
    if cx.default_global::<Services>().stopping {
        return;
    }
    let enabled = Service::Mcp.saved(cx).enabled;
    // Another key, or none, ends what the old one was allowed.
    let held = cx.default_global::<Services>().key.as_ref();
    let changed = match &found {
        key::Provision::Ready { key, .. } => held.is_none_or(|(old, _)| old != key),
        key::Provision::Locked => enabled,
        key::Provision::Unavailable(_) => false,
    };
    if changed {
        permission::new_run(cx);
    }
    let s = cx.default_global::<Services>();
    s.key_busy = false;
    match found {
        key::Provision::Ready { key, saved } => {
            if changed {
                s.mcp = None;
            }
            s.key = Some((key, saved));
            s.old_may_return &= !saved;
        }
        // Turned off while reading: the next start reads again.
        key::Provision::Locked if !enabled => {}
        key::Provision::Locked => {
            s.mcp = None;
            s.key = None;
            s.key_locked = true;
            s.mcp_error = Some(
                "The saved access key is locked or unreadable. Unlock the system credential store and Retry, or rotate the credential to replace it."
                    .into(),
            );
        }
        key::Provision::Unavailable(error) => s.mcp_error = Some(error),
    }
    // The setting may have been turned off while the store was busy.
    if s.key.is_some() && enabled {
        start(Service::Mcp, Service::Mcp.preferred_port(cx), cx);
    }
    cx.refresh_windows();
}

/// Read the store again, for a locked key or one that is not saved.
pub(crate) fn retry(cx: &mut App) {
    let s = cx.default_global::<Services>();
    if s.key_busy || s.key.as_ref().is_some_and(|(_, saved)| *saved) {
        return;
    }
    let session = s.key.as_ref().map(|(key, _)| key.clone());
    s.key_locked = false;
    s.key_busy = true;
    s.mcp_error = None;
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        let found = key::provision(session, cx).await;
        cx.update(|cx| install(found, cx));
    })
    .detach();
}

/// Refuse the old key at once, then replace it.
pub(crate) fn rotate(cx: &mut App) {
    let s = cx.default_global::<Services>();
    if s.key_busy {
        return;
    }
    // Dropping the server closes its connections.
    s.mcp = None;
    s.mcp_error = None;
    s.key = None;
    s.key_locked = false;
    s.key_busy = true;
    permission::new_run(cx);
    cx.refresh_windows();
    cx.spawn(async move |cx| {
        let (next, old_may_return) = key::replace(cx).await;
        cx.update(|cx| {
            let unsaved = matches!(next, key::Provision::Ready { saved: false, .. });
            cx.global_mut::<Services>().old_may_return = old_may_return;
            install(next, cx);
            if unsaved && !old_may_return {
                report(
                    Service::Mcp,
                    "The new key could not be saved. The old key stays refused. This key lasts until Blue quits."
                        .into(),
                    cx,
                );
            }
        });
    })
    .detach();
}

pub(crate) fn copy_key(cx: &mut App) -> bool {
    let Some(server) = cx.try_global::<Services>().and_then(|s| s.mcp.as_ref()) else {
        return false;
    };
    cx.write_to_clipboard(ClipboardItem::new_string(server.credential().to_owned()));
    true
}

pub(crate) fn copy_config(client: mcp::Client, cx: &mut App) -> bool {
    let Some(server) = cx.try_global::<Services>().and_then(|s| s.mcp.as_ref()) else {
        return false;
    };
    let text = client.config(server.port(), server.credential());
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    true
}

fn restart(service: Service, preferred: u16, cx: &mut App) {
    match service {
        Service::Osc => restart_osc_with(preferred, cx, osc::Server::start),
        Service::Mcp => {
            let s = cx.default_global::<Services>();
            match (&s.mcp, &s.key) {
                (Some(current), Some((key, _))) if current.port() != preferred => {
                    let active = current.port();
                    // Bind first so a failed restart cannot stop the listener.
                    // Never move from one fallback port to another.
                    match mcp::Server::start(preferred, key) {
                        Ok(server) if preferred == 0 || server.port() == preferred => {
                            s.mcp = Some(server);
                            s.mcp_error = None;
                            permission::new_run(cx);
                        }
                        Ok(_) => s.mcp_error = Some(still_busy(preferred, active)),
                        Err(error) => s.mcp_error = Some(error),
                    }
                    cx.refresh_windows();
                }
                (Some(_), _) => s.mcp_error = None,
                (None, _) => start(service, preferred, cx),
            }
        }
    }
}

fn restart_osc_with(
    preferred: u16,
    cx: &mut App,
    bind: impl FnOnce(u16) -> Result<osc::Server, String>,
) {
    let s = cx.default_global::<Services>();
    let Some(current) = &s.osc else {
        return start(Service::Osc, preferred, cx);
    };
    let active = current.port();
    if preferred == active {
        current.discard_pending();
        s.osc_error = None;
    } else {
        // Bind first so a failed restart cannot stop the running listener.
        // Never move from one fallback port to another.
        match bind(preferred) {
            Ok(replacement) if preferred == 0 || replacement.port() == preferred => {
                s.osc = Some(replacement);
                s.osc_error = None;
            }
            Ok(_) => s.osc_error = Some(still_busy(preferred, active)),
            Err(error) => s.osc_error = Some(error),
        }
    }
    cx.refresh_windows();
}

fn still_busy(preferred: u16, active: u16) -> String {
    format!("Port {preferred} is busy. Still listening on port {active}.")
}

fn stop(service: Service, cx: &mut App) {
    let s = cx.default_global::<Services>();
    match service {
        Service::Osc => {
            s.osc = None;
            s.osc_error = None;
        }
        Service::Mcp => {
            s.mcp = None;
            s.mcp_error = None;
            // Turning MCP on again reads a locked store again.
            s.key_locked = false;
            permission::new_run(cx);
        }
    }
    let s = cx.default_global::<Services>();
    if s.osc.is_none() && s.mcp.is_none() {
        s.monitor = None;
    }
    cx.refresh_windows();
}

/// Poll the running servers.
fn watch(cx: &mut App) {
    let s = cx.global_mut::<Services>();
    if s.monitor.is_some() || (s.osc.is_none() && s.mcp.is_none()) {
        return;
    }
    let token = Rc::new(());
    s.monitor = Some(token.clone());
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(25))
                .await;
            if !cx.update(|cx| poll(&token, cx)) {
                break;
            }
        }
    })
    .detach();
}

/// The active project, after dropping one that has been replaced or closed.
fn active_target(cx: &mut App) -> Option<(Target, Entity<Workbench>)> {
    let target = cx.try_global::<Services>()?.target.clone()?;
    let owner = target.owner.upgrade();
    let shown = owner.as_ref().is_some_and(|owner| {
        target
            .main
            .update(cx, |_, window, cx| {
                crate::window_content_id(window, cx) == Some(owner.entity_id())
            })
            .unwrap_or(false)
    });
    if !shown {
        deselect(cx);
        return None;
    }
    Some((target, owner?))
}

fn poll(token: &Rc<()>, cx: &mut App) -> bool {
    let s = cx.global::<Services>();
    if !s
        .monitor
        .as_ref()
        .is_some_and(|running| Rc::ptr_eq(running, token))
    {
        return false;
    }
    let active = active_target(cx);
    permission::tick(cx);
    let s = cx.global::<Services>();
    let request = s.mcp.as_ref().and_then(mcp::Server::next_request);
    let change = s
        .mcp
        .as_ref()
        .and_then(mcp::Server::next_change)
        .and_then(mcp::Request::into_change);
    // Without a project the command is read and dropped.
    let command = s.osc.as_ref().and_then(osc::Server::next_command);
    if let Some(error) = s.osc.as_ref().and_then(osc::Server::take_diagnostic)
        && s.osc_error.as_ref() != Some(&error)
    {
        report(Service::Osc, error, cx);
    }
    #[cfg(test)]
    if command.is_some() {
        cx.global_mut::<Services>().osc_received += 1;
    }
    if let Some(request) = request {
        answer(request, active.as_ref().map(|(_, owner)| owner), cx);
    }
    if let Some(change) = change {
        permission::receive(change, cx);
    }
    if let Some(command) = command
        && let Some((target, owner)) = active
    {
        // A modal in another window can still own an uncommitted operation.
        let frames = owner.read(cx).control_frames();
        let allowed = (target.source == target.main || frames.contains(&target.source))
            && frames.iter().all(|handle| {
                handle
                    .update(cx, |_, window, cx| {
                        // Stop also ends an action waiting for permission.
                        let stops_prompt = matches!(command, osc::Command::ScoreStop)
                            && owner.read(cx).script_prompt_open(cx);
                        (stops_prompt || !window.has_active_dialog(cx))
                            && owner.read(cx).owns_control_frame(window, cx)
                    })
                    .unwrap_or(false)
            });
        if allowed {
            let _ = target.main.update(cx, |_, window, cx| {
                owner.update(cx, |view, cx| view.osc_command(command, window, cx));
            });
        }
    }
    true
}

/// Answer from committed data only. Reads never ask for permission.
fn answer(request: mcp::Request, owner: Option<&Entity<Workbench>>, cx: &mut App) {
    let Some(owner) = owner else {
        let result = match request.query() {
            mcp::Query::EngineStatus => Ok(inspect::engine_status(false, "stopped", None)),
            _ => Err(inspect::no_project()),
        };
        return request.respond(result);
    };
    if matches!(request.query(), mcp::Query::Change(_)) {
        unreachable!("changes arrive apart from reads");
    }
    if *request.query() == mcp::Query::Csd {
        return generate_csd(request, owner, cx);
    }
    let result = owner.read(cx).control_inspect(request.query(), cx);
    request.respond(result);
}

fn generate_csd(request: mcp::Request, owner: &Entity<Workbench>, cx: &mut App) {
    // One compile at a time, however many clients ask.
    if cx.global::<Services>().compiling {
        return request.respond(Err(mcp::Failure::new(
            "BUSY",
            "A CSD is already being generated. Try again.",
        )));
    }
    let Some((document, receipt)) = owner.read(cx).control_document(cx) else {
        return request.respond(Err(inspect::no_project()));
    };
    cx.global_mut::<Services>().compiling = true;
    let compile = cx
        .background_executor()
        .spawn(async move { inspect::csd(&document) });
    let owner = owner.downgrade();
    cx.spawn(async move |cx| {
        let csd = compile.await;
        cx.update(|cx| {
            cx.global_mut::<Services>().compiling = false;
            let current = active_target(cx).is_some_and(|(_, active)| {
                Some(&active) == owner.upgrade().as_ref()
                    && active.read(cx).control_document(cx).map(|found| found.1)
                        == Some(receipt.clone())
            });
            request.respond(if current {
                csd.and_then(|csd| inspect::csd_result(receipt, csd))
            } else {
                Err(mcp::Failure::new(
                    "CONFLICT",
                    "The active project changed while generating the CSD. Reread the current project receipt and retry.",
                ))
            });
        });
    })
    .detach();
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lifecycle {
    use super::{Services, install, key, shutdown};
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn credential_reply_cannot_restart_a_retired_service(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.default_global::<Services>().key_busy = true;
            shutdown(cx).detach();
            install(
                key::Provision::Ready {
                    key: "test".into(),
                    saved: false,
                },
                cx,
            );
            let services = cx.global::<Services>();
            assert!(!services.key_busy);
            assert!(services.key.is_none());
            assert!(services.mcp.is_none());
        });
    }
}
