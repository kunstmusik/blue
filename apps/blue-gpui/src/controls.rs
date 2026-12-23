//! Listeners belong to one explicitly selected workbench. A different project
//! (including replacement in the same native window) requires a fresh Start.
use crate::workbench::Workbench;
use blue_host::{mcp, osc};
use gpui_kit::{component::WindowExt, *};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Service {
    Osc,
    Mcp,
}

#[derive(Default)]
pub(crate) struct Status {
    pub port: Option<u16>,
    pub error: Option<String>,
}

#[derive(Clone)]
struct Target {
    owner: WeakEntity<Workbench>,
    main: AnyWindowHandle,
    source: AnyWindowHandle,
}

#[derive(Default)]
struct Services {
    target: Option<Target>,
    monitor: Option<Rc<()>>,
    osc: Option<osc::Server>,
    mcp: Option<mcp::Server>,
    #[cfg(test)]
    osc_received: usize,
    osc_error: Option<String>,
    mcp_error: Option<String>,
}
impl Global for Services {}

pub(crate) fn select(
    owner: WeakEntity<Workbench>,
    main: AnyWindowHandle,
    source: AnyWindowHandle,
    cx: &mut App,
) {
    let services = cx.default_global::<Services>();
    if let Some(target) = &mut services.target
        && target.owner == owner
    {
        if target.source != source {
            target.source = source;
            if let Some(osc) = &services.osc {
                osc.discard_pending();
            }
        }
        return;
    }
    clear(cx);
    cx.default_global::<Services>().target = Some(Target {
        owner,
        main,
        source,
    });
}

pub(crate) fn retire(id: EntityId, cx: &mut App) {
    if cx
        .try_global::<Services>()
        .and_then(|s| s.target.as_ref())
        .is_some_and(|target| target.owner.entity_id() == id)
    {
        clear(cx);
    }
}

pub(crate) fn clear(cx: &mut App) {
    if let Some(current) = cx.try_global::<Services>() {
        let refresh =
            current.monitor.is_some() || current.osc_error.is_some() || current.mcp_error.is_some();
        *cx.global_mut::<Services>() = Services::default();
        if refresh {
            cx.refresh_windows();
        }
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
        },
        Service::Mcp => Status {
            port: s.mcp.as_ref().map(mcp::Server::port),
            error: s.mcp_error.clone(),
        },
    }
}

pub(crate) fn copy_credential(cx: &mut App) -> bool {
    let Some(server) = cx.try_global::<Services>().and_then(|s| s.mcp.as_ref()) else {
        return false;
    };
    cx.write_to_clipboard(ClipboardItem::new_string(server.credential().to_owned()));
    true
}

pub(crate) fn start(service: Service, preferred: u16, cx: &mut App) {
    let s = cx.default_global::<Services>();
    let target = s
        .target
        .as_ref()
        .and_then(|t| t.owner.upgrade())
        .ok_or_else(|| "Select an editable project first.".to_owned());
    match service {
        Service::Osc if s.osc.is_none() => match target.and_then(|_| osc::Server::start(preferred))
        {
            Ok(server) => {
                s.osc = Some(server);
                s.osc_error = None;
            }
            Err(error) => s.osc_error = Some(error),
        },
        Service::Mcp if s.mcp.is_none() => match target.and_then(|_| mcp::Server::start(preferred))
        {
            Ok(server) => {
                s.mcp = Some(server);
                s.mcp_error = None;
            }
            Err(error) => s.mcp_error = Some(error),
        },
        _ => return,
    }
    if s.monitor.is_none() && (s.osc.is_some() || s.mcp.is_some()) {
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
    cx.refresh_windows();
}

pub(crate) fn restart_osc(preferred: u16, cx: &mut App) -> bool {
    restart_osc_with(preferred, cx, osc::Server::start)
}

fn restart_osc_with(
    preferred: u16,
    cx: &mut App,
    bind: impl FnOnce(u16) -> Result<osc::Server, String>,
) -> bool {
    let s = cx.default_global::<Services>();
    let Some(current) = &s.osc else {
        return false;
    };
    if s.target
        .as_ref()
        .and_then(|target| target.owner.upgrade())
        .is_none()
    {
        clear(cx);
        return false;
    }
    let result = if preferred == current.port() {
        current.discard_pending();
        let _ = current.take_diagnostic();
        Ok(None)
    } else {
        // Bind first so a failed restart cannot stop the running listener.
        bind(preferred).map(Some)
    };
    let success = match result {
        Ok(replacement) => {
            if let Some(server) = replacement {
                s.osc = Some(server);
            }
            s.osc_error = None;
            true
        }
        Err(error) => {
            s.osc_error = Some(error);
            false
        }
    };
    cx.refresh_windows();
    success
}

pub(crate) fn stop(service: Service, cx: &mut App) {
    let s = cx.default_global::<Services>();
    match service {
        Service::Osc => {
            s.osc = None;
            s.osc_error = None;
        }
        Service::Mcp => {
            s.mcp = None;
            s.mcp_error = None;
        }
    }
    if s.osc.is_none() && s.mcp.is_none() {
        s.monitor = None;
    }
    cx.refresh_windows();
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
    let Some(target) = s.target.clone() else {
        return false;
    };
    let Some(owner) = target.owner.upgrade() else {
        clear(cx);
        return false;
    };
    let request = s.mcp.as_ref().and_then(mcp::Server::next_request);
    let command = s.osc.as_ref().and_then(osc::Server::next_command);
    if let Some(error) = s.osc.as_ref().and_then(osc::Server::take_diagnostic)
        && s.osc_error.as_ref() != Some(&error)
    {
        cx.global_mut::<Services>().osc_error = Some(error);
        cx.refresh_windows();
    }
    if request.is_none() && command.is_none() {
        return true;
    }
    #[cfg(test)]
    if command.is_some() {
        cx.global_mut::<Services>().osc_received += 1;
    }
    // A modal in another window can still own an uncommitted operation.
    let allow_command = command.is_some() && {
        let frames = owner.read(cx).control_frames();
        (target.source == target.main || frames.contains(&target.source))
            && frames.iter().all(|handle| {
                handle
                    .update(cx, |_, window, cx| {
                        // Stop also ends an action waiting for permission.
                        let stops_prompt = matches!(command, Some(osc::Command::ScoreStop))
                            && owner.read(cx).script_prompt_open(cx);
                        (stops_prompt || !window.has_active_dialog(cx))
                            && owner.read(cx).owns_control_frame(window, cx)
                    })
                    .unwrap_or(false)
            })
    };
    let valid = target
        .main
        .update(cx, |_, window, cx| {
            if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                return false;
            }
            if let Some(request) = request {
                let workbench = owner.read(cx);
                let response = match request.query() {
                    mcp::Query::ProjectSummary => workbench.control_summary(cx),
                    mcp::Query::ScoreObjects(query) => workbench.control_score_objects(query, cx),
                };
                request.respond(response);
            }
            if allow_command && let Some(command) = command {
                owner.update(cx, |view, cx| view.osc_command(command, window, cx));
            }
            true
        })
        .unwrap_or(false);
    if !valid {
        retire(owner.entity_id(), cx);
    }
    valid
}

#[cfg(test)]
mod tests;
