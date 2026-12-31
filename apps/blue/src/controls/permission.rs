//! The user's permission for MCP tools that change, play or render a project.
//! Nothing is saved. A permission belongs to one project and one server run.
use super::{Services, active_target};
use crate::script_permission::{choice_dialog, shown};
use crate::style::DialogActionRole;
use blue_host::mcp::{
    ChangeRequest, Failure,
    edit::{Action, Permission},
};
use gpui_kit::{
    component::{WindowExt as _, dialog::DialogId},
    *,
};
use std::{
    collections::VecDeque,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const ANSWER_LIMIT: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_secs(30);

/// The project a permission was given for.
type Scope = (EntityId, String);

#[derive(Default)]
pub(super) struct Permissions {
    scope: Option<Scope>,
    allowed: [bool; 3],
    /// Refused a moment ago, so not asked again yet.
    quiet: [Option<u64>; 3],
    /// Calls that wait for the open prompt.
    waiting: VecDeque<ChangeRequest>,
    prompt: Option<Prompt>,
    /// Counts prompts and refusals, to drop a late timer or answer.
    count: u64,
    /// Set when a permission ends, for actions that are still on the way.
    revoked: [Arc<AtomicBool>; 3],
    /// The text of the latest prompt.
    #[cfg(test)]
    pub(super) asked: Vec<String>,
}

#[cfg(test)]
impl Permissions {
    /// The calls in hand, the asking one included.
    pub(super) fn held(&self) -> usize {
        self.waiting.len() + usize::from(self.prompt.is_some())
    }
}

struct Prompt {
    number: u64,
    permission: Permission,
    /// The call that asked.
    request: ChangeRequest,
    /// Dies with the dialog.
    live: Weak<()>,
    window: AnyWindowHandle,
    dialog: DialogId,
}

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Deny,
    Once,
    UntilStop,
}

const EDIT_WARNING: &str = "An edit can contain Csound code, which runs when the project plays, perhaps at once, and can write files or start commands.";

/// Untrusted text that cannot end the quotation around it.
fn quoted(text: &str) -> String {
    shown(text).replace('"', "'")
}

fn state(cx: &mut App) -> &mut Permissions {
    &mut cx.default_global::<Services>().permissions
}

fn denied(permission: Permission) -> Failure {
    let what = match permission {
        Permission::Edit => "edit the project",
        Permission::Playback => "control playback",
        Permission::Render => "render to disk",
    };
    Failure::new(
        "ACCESS_DENIED",
        format!("The user did not allow MCP clients to {what}."),
    )
}

fn scope(cx: &mut App) -> Option<Scope> {
    let (_, owner) = active_target(cx)?;
    let document = owner.read(cx).control_document_id(cx)?;
    Some((owner.entity_id(), document))
}

/// Permissions of another project end here.
fn bind(scope: &Scope, cx: &mut App) {
    if state(cx).scope.as_ref().is_some_and(|bound| bound != scope) {
        end(cx);
    }
    state(cx).scope = Some(scope.clone());
}

/// A tool call that needs permission has arrived, or has waited its turn.
pub(super) fn receive(request: ChangeRequest, cx: &mut App) {
    if request.cancelled() {
        return;
    }
    let Some(scope) = scope(cx) else {
        return request.respond(Err(blue_host::mcp::inspect::no_project()));
    };
    bind(&scope, cx);
    let permission = request.query().permission();
    let permissions = state(cx);
    let allowed = permissions.allowed[permission as usize];
    let quiet = permissions.quiet[permission as usize].is_some();
    if !allowed && !quiet && permissions.prompt.is_some() {
        return permissions.waiting.push_back(request);
    }
    if allowed {
        return run(request, cx);
    }
    if quiet {
        return request.respond(Err(denied(permission)));
    }
    ask(request, cx);
}

/// Act, after checking again that the call still fits the project.
fn run(request: ChangeRequest, cx: &mut App) {
    let Some((target, owner)) = active_target(cx) else {
        return request.respond(Err(blue_host::mcp::inspect::no_project()));
    };
    // The closure is dropped, and with it the request, if the window is gone.
    let _ = target.main.update(cx, |_, window, cx| {
        owner.update(cx, |workbench, cx| {
            if let Err(failure) = workbench.control_check(request.query(), window, cx) {
                return request.respond(Err(failure));
            }
            workbench.control_change(request, window, cx);
        })
    });
}

fn ask(request: ChangeRequest, cx: &mut App) {
    let Some((target, owner)) = active_target(cx) else {
        return request.respond(Err(blue_host::mcp::inspect::no_project()));
    };
    let permission = request.query().permission();
    let client = request.client().map_or_else(
        || "An MCP client".into(),
        |name| {
            format!(
                "An MCP client with the self-reported name \"{}\"",
                quoted(name)
            )
        },
    );
    let edit_allowed = state(cx).allowed[Permission::Edit as usize];
    let number = {
        let permissions = state(cx);
        permissions.count += 1;
        permissions.count
    };
    let live = Rc::new(());
    let weak = Rc::downgrade(&live);
    let opened = target.main.update(cx, |_, window, cx| {
        // A call that could not act now does not ask.
        let (project, keys) = owner.update(cx, |workbench, cx| {
            workbench.control_check(request.query(), window, cx)?;
            let name = quoted(&workbench.control_project_name(cx));
            Ok::<_, Failure>((name, workbench.control_project_keys(cx)))
        })?;
        // What a client wrote stays, whatever became of its permission.
        let edited = keys.iter().any(|key| {
            cx.try_global::<Services>()
                .is_some_and(|services| services.edited.contains(key))
        });
        let warning = match permission {
            Permission::Edit => Some(EDIT_WARNING),
            _ => (edit_allowed || edited).then_some(super::RUN_WARNING),
        };
        let wants = match &request.query().action {
            Action::Render { filename, choose } => {
                let place = if *choose {
                    "a folder that you pick"
                } else {
                    "the project folder"
                };
                let file = quoted(filename);
                format!("render \"{project}\" to a new file \"{file}\" in {place}")
            }
            _ if permission == Permission::Edit => format!("edit \"{project}\""),
            _ => format!("control playback of \"{project}\""),
        };
        let lines: Vec<String> = (warning.map(str::to_owned).into_iter())
            .chain([format!("{client} wants to {wants}.")])
            .collect();
        #[cfg(test)]
        state(cx).asked.clone_from(&lines);
        let dialog = Rc::new(std::cell::Cell::new(None::<DialogId>));
        let answer: crate::script_permission::Answer = Rc::new({
            let dialog = dialog.clone();
            move |choice, window, cx| {
                if let Some(id) = dialog.take() {
                    window.close_dialog_by_id(id, cx);
                    let answer = [Answer::Deny, Answer::Once, Answer::UntilStop][choice];
                    // This window is borrowed until the dialog's event ends.
                    cx.defer(move |cx| resolve(number, answer, cx));
                }
            }
        });
        let id = choice_dialog(
            "Allow MCP Client?",
            lines,
            vec![
                ("mcp-deny", "Don't Allow", DialogActionRole::Primary),
                ("mcp-once", "Allow Once", DialogActionRole::Neutral),
                (
                    "mcp-until-stop",
                    "Allow Until MCP Stops",
                    DialogActionRole::Neutral,
                ),
            ],
            live,
            window,
            cx,
            answer,
        );
        dialog.set(Some(id));
        Ok::<_, Failure>(id)
    });
    let dialog = match opened {
        Ok(Ok(dialog)) => dialog,
        Ok(Err(failure)) => return request.respond(Err(failure)),
        Err(_) => return request.respond(Err(denied(permission))),
    };
    state(cx).prompt = Some(Prompt {
        number,
        permission,
        request,
        live: weak,
        window: target.main,
        dialog,
    });
    cx.spawn(async move |cx| {
        cx.background_executor().timer(ANSWER_LIMIT).await;
        cx.update(|cx| resolve(number, Answer::Deny, cx));
    })
    .detach();
}

/// The prompt is over. A late answer to an earlier one does nothing.
fn resolve(number: u64, answer: Answer, cx: &mut App) {
    let Some(prompt) = state(cx).prompt.take_if(|prompt| prompt.number == number) else {
        return;
    };
    close(prompt.window, prompt.dialog, cx);
    let Prompt {
        permission,
        request,
        ..
    } = prompt;
    let slot = permission as usize;
    // The user may answer after the project or the client has gone.
    let current = scope(cx);
    let answer = if request.cancelled() || current != state(cx).scope {
        Answer::Deny
    } else {
        answer
    };
    let mut waiting = std::mem::take(&mut state(cx).waiting);
    match answer {
        Answer::Deny => {
            request.respond(Err(denied(permission)));
            // The calls behind this one share its answer.
            for other in std::mem::take(&mut waiting) {
                if other.query().permission() == permission {
                    other.respond(Err(denied(permission)));
                } else {
                    waiting.push_back(other);
                }
            }
            refuse_quietly(permission, cx);
        }
        Answer::Once => run(request, cx),
        Answer::UntilStop => {
            state(cx).allowed[slot] = true;
            cx.refresh_windows();
            run(request, cx);
        }
    }
    for other in waiting {
        receive(other, cx);
    }
}

/// Refuse this permission without asking for a while.
fn refuse_quietly(permission: Permission, cx: &mut App) {
    let slot = permission as usize;
    let permissions = state(cx);
    permissions.count += 1;
    let number = permissions.count;
    permissions.quiet[slot] = Some(number);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(QUIET).await;
        cx.update(|cx| {
            let quiet = &mut state(cx).quiet[slot];
            if *quiet == Some(number) {
                *quiet = None;
            }
        });
    })
    .detach();
}

fn close(window: AnyWindowHandle, dialog: DialogId, cx: &mut App) {
    // The window may be the one that is being updated now.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            if window.has_active_dialog(cx) {
                window.close_dialog_by_id(dialog, cx);
            }
        });
    });
}

/// Called on every poll: a client that left, or a prompt that is gone, refuses.
pub(super) fn tick(cx: &mut App) {
    let permissions = state(cx);
    permissions.waiting.retain(|request| !request.cancelled());
    if let Some(prompt) = &permissions.prompt
        && (prompt.request.cancelled() || prompt.live.upgrade().is_none())
    {
        let number = prompt.number;
        resolve(number, Answer::Deny, cx);
    }
}

/// Withdraw every permission and refuse whatever waits.
pub(super) fn end(cx: &mut App) {
    let permissions = state(cx);
    let prompt = permissions.prompt.take();
    let waiting = std::mem::take(&mut permissions.waiting);
    for flag in &permissions.revoked {
        flag.store(true, Ordering::Release);
    }
    *permissions = Permissions {
        count: permissions.count,
        ..Permissions::default()
    };
    cx.refresh_windows();
    for request in waiting {
        let permission = request.query().permission();
        request.respond(Err(denied(permission)));
    }
    if let Some(prompt) = prompt {
        prompt.request.respond(Err(denied(prompt.permission)));
        close(prompt.window, prompt.dialog, cx);
    }
}

/// What the active project's MCP clients may do.
pub(crate) fn allowed(cx: &App) -> [bool; 3] {
    cx.try_global::<Services>()
        .map_or_else(Default::default, |services| services.permissions.allowed)
}

/// Allow ahead for this project and server run, or withdraw, from Settings.
pub(crate) fn set(permission: Permission, allow: bool, cx: &mut App) {
    if allow {
        if cx.default_global::<Services>().mcp.is_none() {
            return;
        }
        let Some(scope) = scope(cx) else {
            return;
        };
        bind(&scope, cx);
        state(cx).quiet[permission as usize] = None;
    } else {
        let flag = std::mem::take(&mut state(cx).revoked[permission as usize]);
        flag.store(true, Ordering::Release);
    }
    state(cx).allowed[permission as usize] = allow;
    cx.refresh_windows();
}

/// Becomes true when this permission ends, however it was given.
pub(crate) fn revoked(permission: Permission, cx: &mut App) -> Arc<AtomicBool> {
    state(cx).revoked[permission as usize].clone()
}

/// The server run is over: forget what clients did in it, and every permission.
pub(super) fn new_run(cx: &mut App) {
    cx.default_global::<Services>().edited.clear();
    end(cx);
}

/// A project with `before` was saved and now has `after`.
pub(crate) fn saved(before: &[String], after: Vec<String>, cx: &mut App) {
    if let Some(services) = cx.try_global::<Services>()
        && before
            .iter()
            .chain(&after)
            .any(|key| services.edited.contains(key))
    {
        note_edit(after, cx);
    }
}

/// A client has edited the project that `keys` name.
pub(crate) fn note_edit(keys: Vec<String>, cx: &mut App) {
    cx.default_global::<Services>().edited.extend(keys);
}
