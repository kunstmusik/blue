//! Whether a project's scripts may run, and asking the user when an action of
//! theirs needs one. Every such action goes through `permit`.
mod helper;
pub(crate) use helper::candidates as java_candidates;
pub(crate) mod store;
#[cfg(test)]
mod tests;

use crate::style::BlueButton;
#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
pub(crate) use helper::TestRuntime;

use crate::project::{Grant, ProjectEditor};
use blue_data::project::{ClojureDependency, ProjectDocument, ScriptKind, ScriptNeeds};
use gpui_kit::{
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogEntrance, DialogId},
    },
    *,
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::{Rc, Weak},
};
use store::PermissionKind;

/// What the chosen button of a dialog does, by its position.
pub(crate) type Answer = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The one open prompt of a project.
pub(crate) struct Pending {
    /// Dies with the dialog, so a closed window leaves nothing behind.
    live: Weak<()>,
    cancelled: Rc<Cell<bool>>,
    window: AnyWindowHandle,
    dialog: Rc<Cell<Option<DialogId>>>,
}

impl Pending {
    pub(crate) fn is_open(&self) -> bool {
        self.live.upgrade().is_some()
    }
}

pub(crate) fn label(kind: ScriptKind) -> &'static str {
    permission_label(kind.into())
}

pub(crate) const CLOJURE_LIBRARIES_REVOCATION: usize = 3;

pub(crate) fn permission_label(kind: PermissionKind) -> &'static str {
    match kind {
        PermissionKind::JavaScript => "JavaScript",
        PermissionKind::Java => "Java (Python and Clojure)",
        PermissionKind::External => "External commands",
        PermissionKind::ClojureLibraries => "Clojure libraries",
    }
}

fn script_labels(needs: &ScriptNeeds) -> String {
    ScriptKind::ALL
        .into_iter()
        .filter(|&kind| needs.get(kind).is_some())
        .map(label)
        .collect::<Vec<_>>()
        .join(" and ")
}

fn labels(needs: &ScriptNeeds) -> String {
    let mut parts: Vec<&'static str> = ScriptKind::ALL
        .into_iter()
        .filter(|&kind| needs.get(kind).is_some())
        .map(label)
        .collect();
    if needs.clojure.is_some() {
        parts.push(permission_label(PermissionKind::ClojureLibraries));
    }
    parts.join(" and ")
}

/// What Play runs. Clips beside the Score ask when one is launched; without
/// their permission the Score plays alone.
pub(crate) fn play_needs(document: &ProjectDocument) -> ScriptNeeds {
    document.render_script_needs(false)
}

/// What compiling Project Audio again would run.
pub(crate) fn restart_needs(document: &ProjectDocument) -> ScriptNeeds {
    play_needs(document).or(document.clip_script_needs())
}

/// Said when a preparation ends because a permission was taken back.
pub(crate) const REVOKED: &str =
    "Playback did not start because the permission to run scripts was withdrawn.";

/// Which permission slots a host configuration would actually exercise.
pub(crate) fn runs_flags(needs: &ScriptNeeds, host: &blue_host::Options) -> [bool; 4] {
    [
        needs.javascript.is_some() && host.javascript,
        needs.java.is_some() && host.java.is_some(),
        needs.external.is_some() && host.external,
        needs.clojure.is_some()
            && host
                .java
                .as_ref()
                .is_some_and(|j| !j.clojure_dependencies.is_empty()),
    ]
}

/// Whether any slot in `runs` was just revoked.
pub(crate) fn overlaps_revoked(runs: [bool; 4], revoked: [bool; 4]) -> bool {
    runs.iter().zip(revoked).any(|(&r, g)| r && g)
}

/// Which slots changed between two revocation counters.
pub(crate) fn revoked_diff(before: [u32; 4], now: [u32; 4]) -> [bool; 4] {
    [
        before[0] != now[0],
        before[1] != now[1],
        before[2] != now[2],
        before[3] != now[3],
    ]
}

/// Whether the user has since taken back a permission that `needs` uses.
pub(crate) fn revoked(needs: &ScriptNeeds, before: [u32; 4], now: [u32; 4]) -> bool {
    ScriptKind::ALL
        .into_iter()
        .any(|kind| needs.get(kind).is_some() && before[kind as usize] != now[kind as usize])
        || (needs.clojure.is_some()
            && before[CLOJURE_LIBRARIES_REVOCATION] != now[CLOJURE_LIBRARIES_REVOCATION])
}

/// Take from a captured host each permission that was taken back since, so
/// that nothing left to compile, such as a clip, runs with it.
pub(crate) fn clear_revoked(host: &mut blue_host::Options, before: [u32; 4], now: [u32; 4]) {
    for kind in ScriptKind::ALL {
        if before[kind as usize] != now[kind as usize] {
            match kind {
                ScriptKind::Java => host.java = None,
                ScriptKind::JavaScript => host.javascript = false,
                ScriptKind::External => host.external = false,
            }
        }
    }
    if before[CLOJURE_LIBRARIES_REVOCATION] != now[CLOJURE_LIBRARIES_REVOCATION]
        && let Some(java) = host.java.as_mut()
    {
        java.clojure_dependencies.clear();
    }
}

/// Text from a project, unable to start a line or to reorder the words around it.
pub(crate) fn visible(text: &str) -> String {
    let mut shown = String::new();
    for c in text.chars() {
        if c.is_control()
            || matches!(c, '\u{00ad}' | '\u{e0000}'..='\u{e007f}' | '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
        {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown
}

/// `visible`, and short enough to leave the rest of a message in view.
pub(crate) fn shown(text: &str) -> String {
    shown_limit(text, 60)
}

fn shown_limit(text: &str, limit: usize) -> String {
    let mut text = visible(text);
    if let Some((end, _)) = text.char_indices().nth(limit - 1)
        && text.chars().count() > limit
    {
        text.truncate(end);
        text.push('…');
    }
    text
}

const MAX_EXTERNAL_PREVIEW_COMMANDS: usize = 20;
const MAX_EXTERNAL_COMMAND_CHARS: usize = 240;

/// The command line's advice, in Blue's words.
pub(crate) fn app_wording(message: String) -> String {
    crate::project::compile_diagnostic(message)
        .replace(
            blue_host::JAVA_DISABLED,
            "Java execution disabled. Allow scripts for this project in Blue first.",
        )
        .replace(
            blue_host::EXTERNAL_DISABLED,
            "External command execution is disabled. Allow external commands for this project in Blue first.",
        )
        .replace(
            blue_host::CLOJURE_DEPENDENCIES_DISABLED,
            "Clojure libraries for this project are not allowed. Allow them in Blue first.",
        )
}

/// One kind, for an action that runs a single script.
pub(crate) fn only(kind: ScriptKind, name: &str) -> ScriptNeeds {
    let mut needs = ScriptNeeds::default();
    *needs.slot(kind) = Some(name.into());
    needs
}

/// Clojure, for an action that runs a single Clojure script or REPL evaluation.
pub(crate) fn only_clojure(name: &str) -> ScriptNeeds {
    ScriptNeeds {
        javascript: None,
        java: Some(name.into()),
        external: None,
        clojure: Some(name.into()),
    }
}

/// The needed kinds that cannot run now.
pub(crate) fn missing(
    editor: &ProjectEditor,
    needs: impl FnOnce(&ProjectDocument) -> ScriptNeeds,
) -> ScriptNeeds {
    let Some(document) = editor.document() else {
        return ScriptNeeds::default();
    };
    let mut needed = needs(document);
    for kind in ScriptKind::ALL {
        if editor.can_run(kind) {
            *needed.slot(kind) = None;
        }
    }
    if document.clojure_dependencies().is_empty() || editor.can_run_clojure_libraries() {
        needed.clojure = None;
    }
    needed
}

/// What to tell a clip launch when Clips start without the scripts they need.
pub(crate) fn clips_left_out(
    document: &ProjectDocument,
    host: &blue_host::Options,
    launch_jar: Option<&Path>,
    cx: &App,
) -> Option<String> {
    let needs = document.clip_script_needs();
    let java = needs.java.is_some() && host.java.is_none();
    if java {
        let chosen = crate::settings::current(cx).java_helper;
        if let Err(what) = helper::find(launch_jar, &chosen, cx) {
            return Some(format!(
                "Clips were left out. {what} Then turn Project Audio off and on."
            ));
        }
    }
    let external_missing = needs.external.is_some() && !host.external;
    let clojure_libs = needs.clojure.is_some()
        && !document.clojure_dependencies().is_empty()
        && host
            .java
            .as_ref()
            .is_none_or(|j| j.clojure_dependencies.as_slice() != document.clojure_dependencies());
    let js_missing = needs.javascript.is_some() && !host.javascript;
    if !java && !js_missing && !external_missing && clojure_libs {
        return Some(
            "Clips were left out because their Clojure libraries were not allowed. Turn Project Audio off and on to try again."
                .into(),
        );
    }
    if !java && !js_missing && external_missing {
        return Some(
            "Clips were left out because their external commands were not allowed. Turn Project Audio off and on to try again."
                .into(),
        );
    }
    (java || js_missing || external_missing).then(|| {
        "Clips were left out because their scripts were not allowed. Turn Project Audio off and on to try again."
            .into()
    })
}

/// Attach the helper to a project that is allowed Java and has none yet.
pub(crate) fn ready_helper(
    project: &Entity<ProjectEditor>,
    cx: &mut App,
) -> Result<(), &'static str> {
    let editor = project.read(cx);
    if editor.grant(ScriptKind::Java).is_none() || editor.can_run(ScriptKind::Java) {
        return Ok(());
    }
    let chosen = crate::settings::current(cx).java_helper;
    let jar = helper::find(editor.launch_jar(), &chosen, cx)?;
    project.update(cx, |editor, cx| {
        editor.use_helper(&jar);
        cx.notify();
    });
    Ok(())
}

/// The same question for a request with no user at Blue, which never asks.
/// A refusal is shown in the output.
pub(crate) fn permitted_unattended(
    project: &Entity<ProjectEditor>,
    needs: impl FnOnce(&ProjectDocument) -> ScriptNeeds,
    cx: &mut App,
) -> bool {
    let needed = missing(project.read(cx), needs);
    let helper = if needed.java.is_some() {
        ready_helper(project, cx)
    } else {
        Ok(())
    };
    if let Err(what) = helper {
        report(project, what.into(), cx);
        return false;
    }
    let needed = missing(project.read(cx), |_| needed);
    let Some(name) = needed
        .javascript
        .as_ref()
        .or(needed.java.as_ref())
        .or(needed.external.as_ref())
        .or(needed.clojure.as_ref())
    else {
        return true;
    };
    let message =
        if needed.javascript.is_none() && needed.java.is_none() && needed.external.is_none() {
            format!(
                "Allow Clojure libraries in Blue first. {} needs {}.",
                shown(name),
                labels(&needed)
            )
        } else if needed.javascript.is_none() && needed.java.is_none() && needed.clojure.is_none() {
            format!(
                "Allow external commands in Blue first. {} needs {}.",
                shown(name),
                labels(&needed)
            )
        } else {
            format!(
                "Allow scripts in Blue first. {} needs {}.",
                shown(name),
                labels(&needed)
            )
        };
    report(project, message, cx);
    false
}

/// Whether the action may go on now. Otherwise the user is asked and `then`
/// runs once after they allow it, with the project as it is by then.
///
/// `then` must not stop or restart anything that is already running.
pub(crate) fn permit(
    project: &Entity<ProjectEditor>,
    needs: impl FnOnce(&ProjectDocument) -> ScriptNeeds,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) -> bool {
    gate(project, needs, false, window, cx, Box::new(then))
}

/// `permit` for an action that is still useful without its scripts: refusing
/// them, or having no helper, lets it go on.
pub(crate) fn permit_or_go_on(
    project: &Entity<ProjectEditor>,
    needs: impl FnOnce(&ProjectDocument) -> ScriptNeeds,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
) -> bool {
    gate(project, needs, true, window, cx, Box::new(then))
}

type Then = Box<dyn FnOnce(&mut Window, &mut App)>;

fn gate(
    project: &Entity<ProjectEditor>,
    needs: impl FnOnce(&ProjectDocument) -> ScriptNeeds,
    optional: bool,
    window: &mut Window,
    cx: &mut App,
    then: Then,
) -> bool {
    let needed = missing(project.read(cx), needs);
    if needed.is_empty() {
        return true;
    }
    let mut jar = None;
    let needs_helper = needed.java.is_some()
        || (needed.clojure.is_some() && !project.read(cx).can_run(ScriptKind::Java));
    if needs_helper {
        let editor = project.read(cx);
        let chosen = crate::settings::current(cx).java_helper;
        match helper::find(editor.launch_jar(), &chosen, cx) {
            Ok(path) => jar = Some(path),
            Err(what) => {
                missing_runtime(project, what, window, cx);
                return optional;
            }
        }
    }
    // Java that was allowed before its helper was found needs no question.
    if ready_helper(project, cx).is_ok() && missing(project.read(cx), |_| needed.clone()).is_empty()
    {
        return true;
    }
    let needed = missing(project.read(cx), |_| needed);
    if !project.read(cx).script_prompt_open() {
        ask(project, needed, jar, optional, window, cx, then);
    }
    false
}

fn ask(
    project: &Entity<ProjectEditor>,
    needed: ScriptNeeds,
    jar: Option<std::path::PathBuf>,
    optional: bool,
    window: &mut Window,
    cx: &mut App,
    then: Then,
) {
    let editor = project.read(cx);
    let name = editor.path().and_then(|path| path.file_name()).map_or_else(
        || "This project".into(),
        |name| format!("\"{}\"", shown(&name.to_string_lossy())),
    );
    let deps: Vec<ClojureDependency> = editor
        .document()
        .map(|doc| doc.clojure_dependencies().to_vec())
        .unwrap_or_default();
    let need_scripts =
        needed.javascript.is_some() || needed.java.is_some() || needed.external.is_some();
    let need_external = needed.external.is_some();
    let need_libs = needed.clojure.is_some() && !deps.is_empty();
    let deps_fp = if need_libs {
        editor.document().map(clojure_fingerprint)
    } else {
        None
    };
    let ext_fp = if need_external {
        editor
            .document()
            .map(|doc| fingerprint(doc, ScriptKind::External))
    } else {
        None
    };
    let clj_unsaved = need_libs
        && deps_fp
            .as_deref()
            .is_some_and(|fp| editor.clojure_libraries_on_disk() != Some(fp));
    let ext_unsaved = need_external
        && ext_fp
            .as_deref()
            .is_some_and(|fp| editor.on_disk(ScriptKind::External) != Some(fp));
    let saved = editor.path().is_some() && store::available(cx) && !clj_unsaved && !ext_unsaved;
    let example = shown(
        needed
            .javascript
            .as_deref()
            .or(needed.java.as_deref())
            .or(needed.external.as_deref())
            .or(needed.clojure.as_deref())
            .unwrap_or_default(),
    );
    let changed = ScriptKind::ALL
        .into_iter()
        .any(|kind| needed.get(kind).is_some() && editor.scripts_changed(kind));
    let libs_changed = need_libs && editor.clojure_libraries_changed();
    // What scripts and libraries can do comes before any text from the project.
    let mut lines = Vec::new();
    if need_external {
        lines.push(
            "External commands run shell commands on this computer with your account's permissions. They can read, change and delete your files and use the network."
                .into(),
        );
    }
    if needed.java.is_some() {
        lines.push(
            "Python and Clojure run in Java with your account's permissions. They can read, change and delete your files and use the network."
                .into(),
        );
    }
    if needed.javascript.is_some() {
        lines.push("JavaScript runs in an isolated interpreter without files or network.".into());
    }
    if need_libs {
        lines.push(
            "Clojure libraries are programs downloaded from Maven Central and Clojars on the internet that run on this computer with your account's permissions."
                .into(),
        );
    }
    if changed {
        lines.push("The scripts changed outside Blue since you last allowed them.".into());
    }
    if libs_changed {
        lines.push(
            "The Clojure library list changed outside Blue since you last allowed it.".into(),
        );
    }
    if need_scripts {
        lines.push(format!(
            "{name} wants to run {}, for example {example}.",
            script_labels(&needed)
        ));
    }
    if need_external {
        let commands = editor
            .document()
            .map(ProjectDocument::external_commands)
            .unwrap_or_default();
        if !commands.is_empty() {
            lines.push(format!("{name} wants to run these external commands:"));
            for cmd in commands.iter().take(MAX_EXTERNAL_PREVIEW_COMMANDS) {
                lines.push(format!(
                    "• {}",
                    shown_limit(cmd, MAX_EXTERNAL_COMMAND_CHARS)
                ));
            }
            if commands.len() > MAX_EXTERNAL_PREVIEW_COMMANDS {
                lines.push(format!(
                    "… and {} more",
                    commands.len() - MAX_EXTERNAL_PREVIEW_COMMANDS
                ));
            }
        }
    }
    if need_libs {
        lines.push(format!(
            "{name} wants to download and load these Clojure libraries from Maven Central and Clojars:"
        ));
        for dep in &deps {
            lines.push(format!(
                "• {} {}",
                visible(&dep.coordinates),
                visible(&dep.version)
            ));
        }
    }

    let title = match (need_scripts, need_libs) {
        (true, true) => "Allow Scripts and Clojure Libraries in This Project?",
        (false, true) => "Allow Clojure Libraries in This Project?",
        _ => "Allow Scripts in This Project?",
    };

    let mut buttons = vec![
        ("scripts-deny", "Don't Allow"),
        ("scripts-once", "Allow Once"),
    ];
    if saved {
        buttons.push(("scripts-always", "Always Allow for This Project"));
    }
    open_dialog(
        project,
        title,
        lines,
        buttons,
        window,
        cx,
        move |choice, project, cancelled, window, cx| {
            let grant = [None, Some(Grant::Once), Some(Grant::Always)][choice];
            let mut refusal = None;
            match grant {
                Some(grant) => {
                    let ext_changed_during_prompt = need_external
                        && !project.read(cx).document().is_some_and(|doc| {
                            Some(fingerprint(doc, ScriptKind::External)) == ext_fp
                        });
                    if ext_changed_during_prompt {
                        let message =
                            "External commands changed while the prompt was open, so nothing ran."
                                .to_owned();
                        if !optional {
                            report(project, message, cx);
                            return;
                        }
                        refusal = Some(message);
                    } else if need_libs {
                        let unchanged = project
                            .read(cx)
                            .document()
                            .is_some_and(|doc| doc.clojure_dependencies() == deps.as_slice());
                        if !unchanged {
                            let message = "The Clojure library list changed while the prompt was open, so nothing ran.".to_owned();
                            if !optional {
                                report(project, message, cx);
                                return;
                            }
                            refusal = Some(message);
                        } else {
                            let fp = deps_fp.unwrap_or_default();
                            project.update(cx, |editor, cx| {
                                for kind in ScriptKind::ALL {
                                    if needed.get(kind).is_some() {
                                        editor.allow(kind, grant);
                                    }
                                }
                                if let Some(jar) = &jar {
                                    editor.use_helper(jar);
                                }
                                editor.allow_clojure_libraries(grant, fp, deps.clone());
                                cx.notify();
                            });
                            if grant == Grant::Always {
                                remember(project, &needed, need_libs, cx);
                            }
                        }
                    } else {
                        project.update(cx, |editor, cx| {
                            for kind in ScriptKind::ALL {
                                if needed.get(kind).is_some() {
                                    editor.allow(kind, grant);
                                }
                            }
                            if let Some(jar) = &jar {
                                editor.use_helper(jar);
                            }
                            cx.notify();
                        });
                        if grant == Grant::Always {
                            remember(project, &needed, false, cx);
                        }
                    }
                }
                None => {
                    let outcome = if optional {
                        "so they do not run"
                    } else {
                        "so nothing ran"
                    };
                    let subject = match (need_scripts, need_libs) {
                        (true, true) => "Scripts and Clojure libraries",
                        (false, true) => "Clojure libraries",
                        _ => "Scripts",
                    };
                    let message = format!(
                        "{subject} were not allowed, {outcome} ({example} needs {}).",
                        labels(&needed)
                    );
                    if !optional {
                        report(project, message, cx);
                        return;
                    }
                    refusal = Some(message);
                }
            }
            let project = project.clone();
            window.defer(cx, move |window, cx| {
                if !cancelled.get() {
                    then(window, cx);
                    // Reported afterwards, as a start clears the messages.
                    if let Some(message) = refusal {
                        report(&project, message, cx);
                    }
                }
            });
        },
    );
}

/// The project's one dialog. The first button is the safe one: it has the focus
/// and Escape chooses it. Return and Space choose the focused button.
fn open_dialog(
    project: &Entity<ProjectEditor>,
    title: &'static str,
    lines: Vec<String>,
    buttons: Vec<(&'static str, &'static str)>,
    window: &mut Window,
    cx: &mut App,
    chosen: impl FnOnce(usize, &Entity<ProjectEditor>, Rc<Cell<bool>>, &mut Window, &mut App) + 'static,
) {
    let live = Rc::new(());
    let cancelled = Rc::new(Cell::new(false));
    let dialog = Rc::new(Cell::new(None));
    let handle = window.window_handle();
    project.update(cx, |editor, _| {
        editor.script_prompt = Some(Pending {
            live: Rc::downgrade(&live),
            cancelled: cancelled.clone(),
            window: handle,
            dialog: dialog.clone(),
        });
    });

    let owner = project.downgrade();
    let chosen = RefCell::new(Some(chosen));
    let answer: Answer = Rc::new({
        let dialog = dialog.clone();
        move |choice, window, cx| {
            // The first answer takes the action, so it runs at most once.
            let Some(chosen) = chosen.borrow_mut().take() else {
                return;
            };
            if let Some(id) = dialog.get() {
                window.close_dialog_by_id(id, cx);
            }
            let Some(project) = owner.upgrade() else {
                return;
            };
            if cancelled.get() {
                return;
            }
            project.update(cx, |editor, _| editor.script_prompt = None);
            chosen(choice, &project, cancelled.clone(), window, cx);
        }
    });

    dialog.set(Some(choice_dialog(
        title, lines, buttons, live, window, cx, answer,
    )));
}

/// A dialog of choices. The first button is the safe one: it has the focus and
/// Escape chooses it. Return and Space choose the focused button. `live` lasts
/// as long as the dialog.
pub(crate) fn choice_dialog(
    title: &'static str,
    lines: Vec<String>,
    buttons: Vec<(&'static str, &'static str)>,
    live: Rc<()>,
    window: &mut Window,
    cx: &mut App,
    answer: Answer,
) -> DialogId {
    let focus: Rc<Vec<FocusHandle>> = Rc::new(buttons.iter().map(|_| cx.focus_handle()).collect());
    let first = focus[0].clone();
    let id = window.open_dialog(cx, move |view, window, _| {
        let _keeps_the_prompt_alive = &live;
        let (enter, escape, focused) = (answer.clone(), answer.clone(), focus.clone());
        crate::style::dialog(view)
            .centered()
            .entrance(DialogEntrance::None)
            .w(crate::style::unit(520.)
                .to_pixels(window.rem_size())
                .min(window.viewport_size().width * 0.90))
            .bg(rgb(crate::style::palette::POPOVER))
            .title(title)
            .close_button(false)
            .overlay_closable(false)
            .on_ok(move |_, window, cx| {
                let choice = focused.iter().position(|focus| focus.is_focused(window));
                enter(choice.unwrap_or(0), window, cx);
                false
            })
            .on_cancel(move |_, window, cx| {
                escape(0, window, cx);
                false
            })
            .child(
                div()
                    .id("script-prompt-lines")
                    .max_h(
                        crate::style::unit(320.)
                            .to_pixels(window.rem_size())
                            .min(window.viewport_size().height * 0.55),
                    )
                    .overflow_y_scroll()
                    .children(lines.iter().enumerate().map(|(index, line)| {
                        div()
                            .debug_selector(move || format!("prompt-line-{index}"))
                            .pb(crate::style::unit(8.))
                            .child(crate::style::observed("permission-message", line.clone()))
                    })),
            )
            .footer(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(crate::style::unit(8.))
                    .children(buttons.iter().zip(focus.iter()).enumerate().map(
                        |(choice, (&(id, label), focus))| {
                            let answer = answer.clone();
                            let button = Button::new(id)
                                .debug_selector(move || id.into())
                                .blue_label(label)
                                .track_focus(focus)
                                .on_click(move |_, window, cx| answer(choice, window, cx));
                            if choice == 0 {
                                button.primary()
                            } else {
                                button
                            }
                        },
                    )),
            )
    });
    first.focus(window, cx);
    id
}

/// End an open prompt, so that its action never runs.
pub(crate) fn cancel(project: &Entity<ProjectEditor>, cx: &mut App) {
    let Some(pending) = project.update(cx, |editor, _| editor.script_prompt.take()) else {
        return;
    };
    pending.cancelled.set(true);
    if pending.live.upgrade().is_some()
        && let Some(id) = pending.dialog.get()
    {
        // The window may be the one that is being updated now.
        cx.defer(move |cx| {
            let _ = pending
                .window
                .update(cx, |_, window, cx| window.close_dialog_by_id(id, cx));
        });
    }
}

/// Show a message in the project's output.
pub(crate) fn report(project: &Entity<ProjectEditor>, message: String, cx: &mut App) {
    project.update(cx, |editor, cx| {
        editor.script_notice = Some(message);
        cx.notify();
    });
}

/// Say what is missing, in place of the question. Like the question it is an
/// in-window dialog, so that opening it does not deactivate the window.
fn missing_runtime(
    project: &Entity<ProjectEditor>,
    what: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    if project.read(cx).script_prompt_open() {
        return;
    }
    open_dialog(
        project,
        "Scripts cannot run",
        vec![what.into()],
        vec![
            ("scripts-cancel", "Cancel"),
            ("scripts-settings", "Open Settings"),
        ],
        window,
        cx,
        |choice, _, _, window, cx| {
            if choice == 1 {
                window.defer(cx, |_, cx| crate::settings::show_scripts(cx));
            }
        },
    );
}

fn fingerprint(document: &ProjectDocument, kind: ScriptKind) -> String {
    blue_host::script_fingerprint(&document.script_source(kind))
}

fn clojure_fingerprint(document: &ProjectDocument) -> String {
    blue_host::script_fingerprint(&document.clojure_dependencies_source())
}

/// Apply what is remembered to a project that was just loaded. The check is of
/// the loaded content, never of a second read.
pub(crate) fn restore(editor: &mut ProjectEditor, cx: &App) {
    let Some(document) = editor.document() else {
        return;
    };
    let path = editor.canonical_path().map(Path::to_owned);
    let on_disk = ScriptKind::ALL.map(|kind| fingerprint(document, kind));
    let clj_on_disk = clojure_fingerprint(document);
    let deps = document.clojure_dependencies().to_vec();
    let settings = crate::settings::current(cx);
    let chosen = settings.java_helper;
    editor.set_user_python_lib(
        (!settings.user_python_lib.is_empty()).then(|| settings.user_python_lib.into()),
    );
    editor.set_on_disk(on_disk.clone());
    editor.set_clojure_libraries_on_disk(clj_on_disk.clone());
    if let Some(path) = path {
        for entry in store::entries(cx) {
            if entry.path != path {
                continue;
            }
            match entry.kind {
                PermissionKind::ClojureLibraries => {
                    if deps.is_empty() || editor.clojure_libraries_grant().is_some() {
                        continue;
                    }
                    if entry.fingerprint != clj_on_disk {
                        editor.set_clojure_libraries_changed();
                        continue;
                    }
                    // Never starts or grants Java by itself.
                    editor.allow_clojure_libraries(
                        Grant::Always,
                        clj_on_disk.clone(),
                        deps.clone(),
                    );
                }
                PermissionKind::JavaScript | PermissionKind::Java | PermissionKind::External => {
                    let kind = match entry.kind {
                        PermissionKind::JavaScript => ScriptKind::JavaScript,
                        PermissionKind::Java => ScriptKind::Java,
                        PermissionKind::External => ScriptKind::External,
                        PermissionKind::ClojureLibraries => unreachable!(),
                    };
                    if editor.grant(kind).is_some() {
                        continue;
                    }
                    if entry.fingerprint != on_disk[kind as usize] {
                        editor.set_scripts_changed(kind);
                        continue;
                    }
                    editor.allow(kind, Grant::Always);
                    if kind == ScriptKind::Java
                        && let Ok(jar) = helper::find(editor.launch_jar(), &chosen, cx)
                    {
                        editor.use_helper(&jar);
                    }
                }
            }
        }
    }
}

/// Store the Always permissions just answered, for the file as it is on disk.
fn remember(
    project: &Entity<ProjectEditor>,
    answered: &ScriptNeeds,
    remember_libs: bool,
    cx: &mut App,
) {
    let editor = project.read(cx);
    let (Some(path), Some(document)) = (editor.canonical_path(), editor.document()) else {
        return;
    };
    let path = path.to_owned();
    let mut allowed: Vec<(PermissionKind, String)> = ScriptKind::ALL
        .into_iter()
        .filter(|&kind| answered.get(kind).is_some())
        .map(|kind| {
            (
                kind.into(),
                editor
                    .on_disk(kind)
                    .map_or_else(|| fingerprint(document, kind), str::to_owned),
            )
        })
        .collect();
    if remember_libs && !document.clojure_dependencies().is_empty() {
        allowed.push((
            PermissionKind::ClojureLibraries,
            clojure_fingerprint(document),
        ));
    }
    if allowed.is_empty() {
        return;
    }
    // A path that cannot be written as text cannot be stored.
    let result = if path.to_str().is_none() {
        Err(std::io::Error::other("The project path is not valid text."))
    } else {
        store::update(cx, |entries| {
            for (kind, fingerprint) in allowed {
                entries.retain(|entry| entry.path != path || entry.kind != kind);
                entries.push(store::Entry {
                    path: path.clone(),
                    kind,
                    fingerprint,
                });
            }
        })
    };
    if let Err(error) = result {
        // What could not be remembered does not claim to be.
        project.update(cx, |editor, cx| {
            // What was stored before stays remembered.
            for kind in ScriptKind::ALL {
                if answered.get(kind).is_some() {
                    editor.allow(kind, Grant::Once);
                }
            }
            if remember_libs && let Some(document) = editor.document() {
                let deps = document.clojure_dependencies().to_vec();
                let fp = clojure_fingerprint(document);
                editor.allow_clojure_libraries(Grant::Once, fp, deps);
            }
            cx.notify();
        });
        report(
            project,
            format!("Scripts are allowed until the project is closed. {error}"),
            cx,
        );
    }
}

/// After a successful Save, keep remembered permissions on the saved scripts.
/// Clojure library grants are never migrated to a different dependency list.
pub(crate) fn saved(editor: &mut ProjectEditor, cx: &mut App) {
    let Some(document) = editor.document() else {
        return;
    };
    let on_disk = ScriptKind::ALL.map(|kind| fingerprint(document, kind));
    let clj_on_disk = clojure_fingerprint(document);
    let before = ScriptKind::ALL.map(|kind| editor.on_disk(kind).map(str::to_owned));
    let path = editor.canonical_path().map(Path::to_owned);
    editor.set_on_disk(on_disk.clone());
    editor.set_clojure_libraries_on_disk(clj_on_disk.clone());
    let Some(path) = path else { return };
    let always = ScriptKind::ALL.map(|kind| editor.grant(kind) == Some(Grant::Always));
    let ext_changed_on_save = editor
        .external_grant_fingerprint()
        .is_some_and(|fp| fp != on_disk[ScriptKind::External as usize]);
    if ext_changed_on_save {
        editor.withdraw(ScriptKind::External);
    }
    let raw_clj_always = editor
        .clojure_libraries_grant_entry()
        .is_some_and(|grant| grant.grant == Grant::Always);
    if editor
        .clojure_libraries_grant_entry()
        .is_some_and(|grant| grant.grant == Grant::Always && grant.fingerprint != clj_on_disk)
    {
        editor.withdraw_clojure_libraries();
    }
    // Most projects have nothing remembered, and their saves leave the store alone.
    if !always.contains(&true)
        && !raw_clj_always
        && store::entries(cx).iter().all(|entry| entry.path != path)
    {
        return;
    }
    if let Err(error) = store::update(cx, |entries| {
        entries.retain_mut(|entry| {
            if entry.path != path {
                return true;
            }
            match entry.kind {
                PermissionKind::ClojureLibraries => entry.fingerprint == clj_on_disk,
                PermissionKind::External => {
                    entry.fingerprint == on_disk[ScriptKind::External as usize]
                }
                PermissionKind::JavaScript | PermissionKind::Java => {
                    let kind = match entry.kind {
                        PermissionKind::JavaScript => ScriptKind::JavaScript as usize,
                        PermissionKind::Java => ScriptKind::Java as usize,
                        PermissionKind::External | PermissionKind::ClojureLibraries => {
                            unreachable!()
                        }
                    };
                    if always[kind] {
                        entry.fingerprint.clone_from(&on_disk[kind]);
                        return true;
                    }
                    // The user's own change under a launch permission. Nothing new
                    // is remembered, and the next open must not blame another program.
                    before[kind].as_ref() != Some(&entry.fingerprint)
                        || entry.fingerprint == on_disk[kind]
                }
            }
        });
    }) {
        editor.script_notice = Some(format!("Could not update script permissions. {error}"));
    }
}

/// End one permission of an open project, and forget it for the file.
pub(crate) fn withdraw(
    project: &Entity<ProjectEditor>,
    kind: impl Into<PermissionKind>,
    cx: &mut App,
) {
    end_grant(project, kind.into(), false, cx);
}

/// The user takes a permission back, which also ends what is being prepared.
pub(crate) fn revoke(
    project: &Entity<ProjectEditor>,
    kind: impl Into<PermissionKind>,
    cx: &mut App,
) {
    end_grant(project, kind.into(), true, cx);
}

fn end_grant(project: &Entity<ProjectEditor>, kind: PermissionKind, revoke: bool, cx: &mut App) {
    let path = project.read(cx).canonical_path().map(Path::to_owned);
    project.update(cx, |editor, cx| {
        match (kind, revoke) {
            (PermissionKind::JavaScript, false) => editor.withdraw(ScriptKind::JavaScript),
            (PermissionKind::JavaScript, true) => editor.revoke(ScriptKind::JavaScript),
            (PermissionKind::Java, false) => editor.withdraw(ScriptKind::Java),
            (PermissionKind::Java, true) => editor.revoke(ScriptKind::Java),
            (PermissionKind::External, false) => editor.withdraw(ScriptKind::External),
            (PermissionKind::External, true) => editor.revoke(ScriptKind::External),
            (PermissionKind::ClojureLibraries, false) => editor.withdraw_clojure_libraries(),
            (PermissionKind::ClojureLibraries, true) => editor.revoke_clojure_libraries(),
        }
        cx.notify();
    });
    if let Some(path) = path
        && let Err(error) = store::remove(cx, &path, kind)
    {
        report(
            project,
            format!("Could not forget the permission. {error}"),
            cx,
        );
    }
}

/// End the remembered permissions that are no longer stored.
pub(crate) fn revoke_removed(project: &Entity<ProjectEditor>, cx: &mut App) {
    let editor = project.read(cx);
    let Some(path) = editor.canonical_path().map(Path::to_owned) else {
        return;
    };
    let entries = store::entries(cx);
    let removed = ScriptKind::ALL.map(|kind| {
        editor.grant(kind) == Some(Grant::Always)
            && !entries.iter().any(|entry| {
                entry.path == path
                    && entry.kind == kind.into()
                    && (kind != ScriptKind::External
                        || editor
                            .external_grant_fingerprint()
                            .is_some_and(|fp| entry.fingerprint == fp))
            })
    });
    let removed_libs = editor.clojure_libraries_grant_entry().is_some_and(|grant| {
        grant.grant == Grant::Always
            && !entries.iter().any(|entry| {
                entry.path == path
                    && entry.kind == PermissionKind::ClojureLibraries
                    && entry.fingerprint == grant.fingerprint
            })
    });
    if removed.contains(&true) || removed_libs {
        project.update(cx, |editor, cx| {
            for kind in ScriptKind::ALL {
                if removed[kind as usize] {
                    editor.revoke(kind);
                }
            }
            if removed_libs {
                editor.revoke_clojure_libraries();
            }
            cx.notify();
        });
    }
}
