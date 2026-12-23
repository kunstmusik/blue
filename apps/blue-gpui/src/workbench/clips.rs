//! Clips is a project-backed grid. The panel owns selection and gestures,
//! while the shared document and project history own every authored change.
mod files_drop;
mod form;
mod launch;
#[cfg(test)]
mod tests;
pub(super) mod transfer;
mod view;
pub(super) use view::Drag;

use super::{PaneActivity, PanelKey, Workbench, files, library_transfer};
use crate::style::unit;
use crate::{
    engine::Player,
    project::{Command, ProjectEditor},
};
use blue_data::project::{
    ClipSoundType, ClipsCellContent, ClipsEdit, ClipsExpected, ClipsSlot, ClipsSnapshot,
    ProjectOperation, ScoreGroupType, StructureEdit,
};
use gpui_kit::{component::WindowExt, *};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
struct Scope {
    document: String,
    revision: u32,
    prompt: Option<u64>,
    window: AnyWindowHandle,
    root: EntityId,
}

#[derive(Clone, Eq, PartialEq)]
enum Target {
    Scene(String),
    Cell(ClipsSlot),
}

impl Target {
    fn scene(&self) -> &str {
        match self {
            Self::Scene(id) => id,
            Self::Cell(slot) => &slot.scene_id,
        }
    }
}

#[derive(Clone)]
enum Action {
    Edit(ClipsEdit),
    Open(form::Seed),
    DeleteScene(String),
    AddTrack,
    Transfer(ClipsSlot, transfer::Source),
    Choose(ClipsSlot, String, bool),
    Place(transfer::Placement),
    CheckPlayback(String, Option<String>),
    Copy(ClipsSlot, String, bool),
}

#[derive(Clone, Default)]
pub(super) struct ModalPresence(Rc<Cell<Option<AnyWindowHandle>>>);

impl ModalPresence {
    pub(super) fn active(&self) -> bool {
        self.0.get().is_some()
    }

    fn open(&self, host: AnyWindowHandle) -> ModalLease {
        self.0.set(Some(host));
        ModalLease(self.clone(), host)
    }
}

struct ModalLease(ModalPresence, AnyWindowHandle);

impl Drop for ModalLease {
    fn drop(&mut self) {
        if self.0.0.get() == Some(self.1) {
            self.0.0.set(None);
        }
    }
}

struct BinClipboard {
    generation: u64,
    document: String,
    xml: Rc<str>,
    mode: blue_data::project::ClipMode,
}

impl Global for BinClipboard {}

pub(super) fn copy_clipboard(
    document: String,
    xml: Rc<str>,
    mode: blue_data::project::ClipMode,
    cx: &mut App,
) {
    let generation = library_transfer::reserve(cx);
    set_bin_clipboard(generation, document, xml, mode, cx);
}

pub(super) fn copy_with_score_clipboard(document: String, xml: Rc<str>, cx: &mut App) {
    // The Score copy already superseded older transfers. Keep this local bin
    // transfer on the same generation without reserving the library clipboard.
    set_bin_clipboard(
        library_transfer::generation(cx),
        document,
        xml,
        blue_data::project::ClipMode::OneShot,
        cx,
    );
}

fn set_bin_clipboard(
    generation: u64,
    document: String,
    xml: Rc<str>,
    mode: blue_data::project::ClipMode,
    cx: &mut App,
) {
    cx.set_global(BinClipboard {
        generation,
        document,
        xml,
        mode,
    });
}

pub(super) struct Clips {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    player: Entity<Player>,
    playback: launch::Playback,
    snapshot: Option<Rc<ClipsSnapshot>>,
    seen: Option<(String, u32)>,
    projection_error: Option<String>,
    modal: ModalPresence,
    selected: Option<Target>,
    check_generation: u64,
    check_task: Option<Task<()>>,
    check_presentation: Option<Subscription>,
    check_busy: bool,
    focus: FocusHandle,
    import: crate::workbench::timeline::audio::import::ImportToken,
    target_focus: FocusHandle,
    scroll: ScrollHandle,
    _observe: Subscription,
    _playback_observe: Subscription,
}

impl Clips {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        player: Entity<Player>,
        modal: ModalPresence,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe(&project, |this, _, cx| this.refresh(cx));
        let playback_observe = cx.observe(&player, |this, _, cx| this.refresh_playback(cx));
        let mut this = Self {
            project,
            owner,
            player,
            playback: launch::Playback::default(),
            snapshot: None,
            seen: None,
            projection_error: None,
            modal,
            selected: None,
            check_generation: 0,
            check_task: None,
            check_presentation: None,
            check_busy: false,
            focus: cx.focus_handle().tab_stop(true),
            import: Default::default(),
            target_focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            _observe: observe,
            _playback_observe: playback_observe,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let p = self.project.read(cx);
        let Some(transport) = p.transport() else {
            if self.seen.take().is_some() {
                self.snapshot = None;
                self.projection_error = None;
                self.selected = None;
                self.playback = launch::Playback::default();
                cx.notify();
            }
            return;
        };
        let patch = &transport.patch;
        let same_project = self
            .seen
            .as_ref()
            .is_some_and(|(document, _)| *document == patch.document);
        if same_project
            && self
                .seen
                .as_ref()
                .is_some_and(|(_, revision)| *revision == patch.revision)
        {
            return;
        }
        self.seen = Some((patch.document.clone(), patch.revision));
        let next = p.history().map(|h| h.document().clips_snapshot());
        self.projection_error = next
            .as_ref()
            .and_then(|next| next.as_ref().err())
            .map(ToString::to_string);
        self.playback = launch::Playback::default();
        if !same_project {
            self.selected = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        self.snapshot = next.and_then(Result::ok).map(Rc::new);
        self.settle_selection();
        self.refresh_playback(cx);
        cx.notify();
    }

    fn settle_selection(&mut self) {
        let Some(view) = &self.snapshot else {
            self.selected = None;
            return;
        };
        if let Some(target) = &self.selected
            && view.scenes.iter().any(|s| s.id == target.scene())
        {
            if let Target::Cell(slot) = &target
                && !view
                    .tracks
                    .iter()
                    .any(|track| track.group_id == slot.group_id && track.track_id == slot.track_id)
            {
                self.selected = Some(Target::Scene(slot.scene_id.clone()));
            }
        } else {
            self.selected = view.scenes.first().map(|s| Target::Scene(s.id.clone()));
        }
    }

    fn owns_frame(&self, window: &Window, cx: &App) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        let Some(pane) = owner.pane_for(PanelKey::Clips, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        owner.panel_window(id, cx) == window.window_handle() && owner.active_panel(id, cx)
    }

    fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        let view = self.snapshot.as_ref()?;
        Some(Scope {
            document: view.document.clone(),
            revision: view.revision,
            prompt: self.project.read(cx).prompt_epoch(),
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    fn current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        let p = self.project.read(cx);
        scope.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(scope.root)
            && self.owns_frame(window, cx)
            && !p.prompt_active()
            && p.prompt_epoch() == scope.prompt
            && p.transport().is_some_and(|transport| {
                transport.patch.document == scope.document
                    && transport.patch.revision == scope.revision
            })
    }

    fn check_playback(
        &mut self,
        scope: Scope,
        scene: String,
        clip: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.player.read(cx).active() || self.check_busy {
            return;
        }
        let Some(document) = self
            .project
            .read(cx)
            .history()
            .map(|history| history.document().clone())
        else {
            return;
        };
        let Some(pane) = self
            .owner
            .upgrade()
            .and_then(|owner| owner.read(cx).pane_for(PanelKey::Clips, cx))
        else {
            return;
        };
        self.check_presentation =
            Some(cx.subscribe(&pane, |this, _, activity: &PaneActivity, _| {
                if !activity.0 {
                    this.check_generation = this.check_generation.wrapping_add(1);
                }
            }));
        self.check_generation = self.check_generation.wrapping_add(1);
        let generation = self.check_generation;
        let transport_epoch = self.player.read(cx).transport_epoch();
        let selection = self.selected.clone();
        let host = scope.window;
        let scene_view = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.scenes.iter().find(|s| s.id == scene));
        let scene_name: String = scene_view
            .map_or(scene.as_str(), |s| s.name.as_str())
            .chars()
            .take(256)
            .collect();
        let mut names = std::collections::HashMap::new();
        if let (Some(snapshot), Some(scene_view)) = (&self.snapshot, scene_view) {
            let tracks: std::collections::HashMap<_, _> = snapshot
                .tracks
                .iter()
                .map(|t| {
                    (
                        (t.group_id.as_str(), t.track_id.as_str()),
                        t.track_name.as_str(),
                    )
                })
                .collect();
            for cell in &scene_view.cells {
                if let ClipsCellContent::Clip { id, name, .. } = &cell.content {
                    if clip.as_ref().is_some_and(|wanted| wanted != id) {
                        continue;
                    }
                    let track = tracks
                        .get(&(cell.group_id.as_str(), cell.track_id.as_str()))
                        .copied()
                        .unwrap_or(cell.track_id.as_str());
                    let track: String = track.chars().take(256).collect();
                    let name: String = name.chars().take(256).collect();
                    names.insert(id.clone(), format!("{scene_name} / {track} / {name}"));
                }
            }
        }
        let label = clip
            .as_ref()
            .and_then(|id| names.get(id))
            .cloned()
            .unwrap_or(scene_name);
        self.check_busy = true;
        cx.notify();
        let executor = cx.background_executor().clone();
        self.check_task = Some(cx.spawn(async move |view, cx| {
            let result = executor.spawn(async move { document.check_clip_playback(&scene, clip.as_deref()) }).await;
            let delivered = host.update(cx, |_, window, cx| {
                let Some(view) = view.upgrade() else { return; };
                view.update(cx, |this, cx| {
                    this.check_busy = false;
                    cx.notify();
                    if this.check_generation != generation || this.selected != selection || !this.current(&scope, window, cx) || this.player.read(cx).active() || this.player.read(cx).transport_epoch() != transport_epoch { return; }
                    let message = match result {
                        Ok(reasons) if reasons.is_empty() => "No supported-clip problems found. Csound compilation, full Score and media checks are deferred until launch.".to_owned(),
                        Ok(reasons) => {
                            let truncated = reasons.len() > 64;
                            let mut lines: Vec<_> = reasons.into_iter().take(64).map(|reason| format!("{}: {}", names.get(&reason.clip_id).map(String::as_str).filter(|name| !name.is_empty()).unwrap_or(&label), reason.message.chars().take(1024).collect::<String>())).collect();
                            if truncated { lines.push("Additional diagnostics omitted.".into()); }
                            lines.join("\n").chars().take(16384).collect()
                        },
                        Err(error) => error.to_string(),
                    };
                    let label: String = label.chars().take(256).collect();
                    let message: String = message.chars().take(16384).collect();
                    this.player.update(cx, |player, cx| player.report_input(format!("Check Playback — {label}\n{message}\n"), cx));
                    if let Some(owner) = this.owner.upgrade() {
                        owner.update(cx, |owner, cx| owner.show_output(window, cx));
                    }
                });
            });
            if delivered.is_err() {
                let _ = view.update(cx, |this, cx| { this.check_busy = false; cx.notify(); });
            }
        }));
    }

    fn act(
        &mut self,
        scope: &Scope,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.current(scope, window, cx) {
            return false;
        }
        if let Action::CheckPlayback(scene, clip) = &action {
            self.check_playback(scope.clone(), scene.clone(), clip.clone(), cx);
            return true;
        }
        let p = self.project.read(cx);
        let Some(history) = p.history() else {
            return false;
        };
        let doc = history.document();
        let command = match action {
            Action::CheckPlayback(..) => unreachable!(),
            Action::Edit(edit) => Command::from(ProjectOperation::Clips(doc.clips_patch(edit))),
            Action::AddTrack => {
                let groups = doc.keyed_score_timeline();
                let edit = groups
                    .iter()
                    .find(|g| g.kind == "tracks" && g.layers.is_empty())
                    .map_or(
                        StructureEdit::AddGroup {
                            group_type: ScoreGroupType::Track,
                            index: groups.len(),
                        },
                        |group| StructureEdit::AddLayer {
                            group: group.key.to_opaque_id(),
                            index: 0,
                        },
                    );
                Command::Operation(
                    Box::new(ProjectOperation::Structure(doc.structure_patch(edit))),
                    "Add Track Layer",
                )
            }
            Action::Transfer(slot, source) => {
                self.transfer_to(scope, slot, source, window, cx);
                return true;
            }
            Action::Choose(slot, clip_id, moving) => {
                let Some(ClipsCellContent::Clip { name, .. }) = self.cell(&slot) else {
                    return false;
                };
                let name = name.clone();
                let Some(origin) = self.origin(window, cx) else {
                    return false;
                };
                let source = transfer::Source::Bin {
                    slot: slot.clone(),
                    clip_id,
                    moving,
                };
                transfer::destination(origin, source, name, None, Some(&slot), window, cx);
                return true;
            }
            Action::Place(source) => {
                let Some(origin) = self.origin(window, cx) else {
                    return false;
                };
                transfer::place(origin, None, source, None, window, cx);
                return true;
            }
            Action::Copy(slot, clip_id, cut) => {
                let Some(ClipsCellContent::Clip { mode, .. }) = self.cell(&slot) else {
                    return false;
                };
                let mode = *mode;
                let xml = match doc.copy_clip_xml(&slot, &clip_id) {
                    Ok(xml) => xml.into(),
                    Err(error) => {
                        files::alert(&error.to_string(), window, cx);
                        return false;
                    }
                };
                if cut {
                    let expected = ClipsExpected::Clip { clip_id };
                    let op = ProjectOperation::Clips(
                        doc.clips_patch(ClipsEdit::ClearCell { slot, expected }),
                    );
                    let command = Command::Operation(Box::new(op), "Cut Clip");
                    if !self.publish(command, window, cx) {
                        return false;
                    }
                }
                copy_clipboard(scope.document.clone(), xml, mode, cx);
                return true;
            }
            Action::Open(seed) => {
                self.open_form(scope.clone(), seed, window, cx);
                return true;
            }
            Action::DeleteScene(scene_id) => {
                let scope = scope.clone();
                let Some((index, scene)) = self.snapshot.as_ref().and_then(|view| {
                    view.scenes
                        .iter()
                        .enumerate()
                        .find(|(_, scene)| scene.id == scene_id)
                }) else {
                    return false;
                };
                let detail = format!(
                    "Remove scene {} “{}” and its Clips and Stop markers?",
                    index + 1,
                    scene.name,
                );
                let answer = window.prompt(
                    PromptLevel::Warning,
                    "Delete scene?",
                    Some(&detail),
                    &["Cancel", "Delete"],
                    cx,
                );
                cx.spawn_in(window, async move |view, cx| {
                    if matches!(answer.await, Ok(1)) {
                        let _ = view.update_in(cx, |view, window, cx| {
                            view.act(
                                &scope,
                                Action::Edit(ClipsEdit::RemoveScene { scene_id }),
                                window,
                                cx,
                            );
                        });
                    }
                })
                .detach();
                return true;
            }
        };
        self.publish(command, window, cx)
    }

    fn publish(&self, command: Command<'_>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.project.read(cx).can_set_range(cx) {
            files::alert("Apply or discard pending project edits first.", window, cx);
            return false;
        }
        self.owner
            .update(cx, |owner, cx| {
                if owner.competing_project_draft(cx) || owner.timeline_renaming(cx) {
                    files::alert("Finish the pending edit first.", window, cx);
                    return false;
                }
                owner.apply_project_command(command, window, cx)
            })
            .unwrap_or(false)
    }

    fn origin(&self, window: &Window, cx: &App) -> Option<transfer::Origin> {
        transfer::Origin::capture(
            self.owner.clone(),
            self.project.clone(),
            PanelKey::Clips,
            window,
            cx,
        )
    }

    fn transfer_to(
        &mut self,
        scope: &Scope,
        slot: ClipsSlot,
        source: transfer::Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(&source, transfer::Source::Bin { slot: original, .. } if original == &slot) {
            return;
        }
        let expected = self.expected(&slot);
        let displaced = match self.cell(&slot) {
            Some(ClipsCellContent::Stop) => Some("the Stop marker".to_owned()),
            Some(ClipsCellContent::Clip { name, .. }) => Some(format!("clip “{name}”")),
            None => None,
        };
        let Some(displaced) = displaced else {
            self.finish_transfer(scope, slot, source, expected, window, cx);
            return;
        };
        let Some(view) = &self.snapshot else { return };
        let Some((row, scene)) = view
            .scenes
            .iter()
            .enumerate()
            .find(|(_, scene)| scene.id == slot.scene_id)
        else {
            return;
        };
        let Some((column, track)) =
            view.tracks.iter().enumerate().find(|(_, track)| {
                track.group_id == slot.group_id && track.track_id == slot.track_id
            })
        else {
            return;
        };
        let detail = format!(
            "{} into scene {} “{}”, {} / {}, and replace {}?",
            source.verb(),
            row + 1,
            scene.name,
            track.group_name,
            view::track_name(track, column),
            displaced
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            "Replace this slot?",
            Some(&detail),
            &["Cancel", "Replace"],
            cx,
        );
        let scope = scope.clone();
        cx.spawn_in(window, async move |view, cx| {
            if matches!(answer.await, Ok(1)) {
                let _ = view.update_in(cx, |view, window, cx| {
                    view.finish_transfer(&scope, slot, source, expected, window, cx);
                });
            }
        })
        .detach();
    }

    fn finish_transfer(
        &mut self,
        scope: &Scope,
        slot: ClipsSlot,
        source: transfer::Source,
        expected: ClipsExpected,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.expected(&slot) != expected {
            return;
        }
        if let transfer::Source::Bin {
            slot: original,
            clip_id,
            ..
        } = &source
        {
            if original == &slot {
                return;
            }
            if !matches!(self.cell(original), Some(ClipsCellContent::Clip { id, .. }) if id == clip_id)
            {
                return;
            }
        }
        let edit = source.edit(slot.clone(), expected, self.project.read(cx), cx);
        match edit {
            Ok(edit) => {
                if self.act(scope, Action::Edit(edit), window, cx) {
                    self.select(Target::Cell(slot), window, cx);
                }
            }
            Err(error) => files::alert(&error, window, cx),
        }
    }

    fn paste_source(&self, independent: bool, cx: &App) -> Option<transfer::Source> {
        if !independent
            && let Some(value) = cx.try_global::<BinClipboard>()
            && value.generation == library_transfer::generation(cx)
            && self.snapshot.as_ref()?.document == value.document
        {
            return Some(transfer::Source::Clipboard {
                generation: value.generation,
                document: value.document.clone(),
                xml: value.xml.clone(),
                mode: value.mode,
            });
        }
        let value = library_transfer::current(cx)?;
        if independent && value.project.is_none() {
            return None;
        }
        transfer::Source::library(
            value,
            independent,
            true,
            &self.snapshot.as_ref()?.document,
            cx,
        )
    }

    fn cell(&self, slot: &ClipsSlot) -> Option<&ClipsCellContent> {
        self.snapshot
            .as_ref()?
            .scenes
            .iter()
            .find(|s| s.id == slot.scene_id)?
            .cells
            .iter()
            .find(|cell| cell.group_id == slot.group_id && cell.track_id == slot.track_id)
            .map(|cell| &cell.content)
    }

    fn expected(&self, slot: &ClipsSlot) -> ClipsExpected {
        match self.cell(slot) {
            None => ClipsExpected::Keep,
            Some(ClipsCellContent::Stop) => ClipsExpected::Stop,
            Some(ClipsCellContent::Clip { id, .. }) => ClipsExpected::Clip {
                clip_id: id.clone(),
            },
        }
    }

    fn stop_action(&self, slot: ClipsSlot) -> Action {
        let expected = self.expected(&slot);
        Action::Edit(if matches!(expected, ClipsExpected::Stop) {
            ClipsEdit::ClearCell { slot, expected }
        } else {
            ClipsEdit::SetStop { slot, expected }
        })
    }

    fn activate(&mut self, target: &Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(window, cx) else {
            return;
        };
        let action = match target {
            Target::Scene(id) => Action::Open(form::Seed::Scene(id.clone())),
            Target::Cell(slot) => match self.cell(slot) {
                Some(ClipsCellContent::Clip {
                    id, object_type, ..
                }) => {
                    let object = if *object_type == "GenericScore" {
                        form::Seed::Text(slot.clone(), id.clone())
                    } else {
                        form::Seed::Clip(slot.clone(), id.clone())
                    };
                    Action::Open(object)
                }
                _ => Action::Edit(ClipsEdit::CreateClip {
                    slot: slot.clone(),
                    expected: self.expected(slot),
                    object_type: ClipSoundType::PianoRoll,
                }),
            },
        };
        self.act(&scope, action, window, cx);
    }

    fn select(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.target_focus, cx);
        self.check_generation = self.check_generation.wrapping_add(1);
        self.selected = Some(target);
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_frame(window, cx)
            || !(self.focus.is_focused(window) || self.target_focus.is_focused(window))
            || window.has_active_dialog(cx)
        {
            return;
        }
        let Some(target) = self.selected.clone() else {
            return;
        };
        if self.keyboard_transport(&target, e, window, cx) {
            return;
        }
        let Some(view) = &self.snapshot else {
            return;
        };
        let Some(row) = view.scenes.iter().position(|s| s.id == target.scene()) else {
            return;
        };
        let col = match &target {
            Target::Scene(_) => 0,
            Target::Cell(slot) => view
                .tracks
                .iter()
                .position(|t| t.group_id == slot.group_id && t.track_id == slot.track_id)
                .map_or(0, |i| i + 1),
        };
        let modifiers = e.keystroke.modifiers;
        if modifiers.secondary(cx) && !modifiers.alt && !modifiers.shift {
            if let Target::Cell(slot) = &target {
                let action = match e.keystroke.key.as_str() {
                    "v" => self
                        .paste_source(false, cx)
                        .map(|source| Action::Transfer(slot.clone(), source)),
                    "c" | "x" => match self.cell(slot) {
                        Some(ClipsCellContent::Clip { id, .. }) => Some(Action::Copy(
                            slot.clone(),
                            id.clone(),
                            e.keystroke.key == "x",
                        )),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(action) = action
                    && let Some(scope) = self.scope(window, cx)
                {
                    cx.stop_propagation();
                    self.act(&scope, action, window, cx);
                }
            }
            return;
        }
        if modifiers.modified() {
            return;
        }
        let (next_row, next_col) = match e.keystroke.key.as_str() {
            "up" => (row.saturating_sub(1), col),
            "down" => ((row + 1).min(view.scenes.len() - 1), col),
            "left" => (row, col.saturating_sub(1)),
            "right" => (row, (col + 1).min(view.tracks.len())),
            "home" => (row, 0),
            "end" => (row, view.tracks.len()),
            "enter" => {
                cx.stop_propagation();
                self.activate(&target, window, cx);
                return;
            }
            "space"
                if let Target::Cell(slot) = &target
                    && !matches!(self.expected(slot), ClipsExpected::Clip { .. }) =>
            {
                cx.stop_propagation();
                if let Some(scope) = self.scope(window, cx) {
                    let action = self.stop_action(slot.clone());
                    self.act(&scope, action, window, cx);
                }
                return;
            }
            "delete" | "backspace" if let Target::Cell(slot) = &target => {
                cx.stop_propagation();
                if let Some(scope) = self.scope(window, cx) {
                    let expected = self.expected(slot);
                    self.act(
                        &scope,
                        Action::Edit(ClipsEdit::ClearCell {
                            slot: slot.clone(),
                            expected,
                        }),
                        window,
                        cx,
                    );
                }
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        let scene_id = view.scenes[next_row].id.clone();
        let target = view
            .tracks
            .get(next_col.saturating_sub(1))
            .filter(|_| next_col > 0)
            .map_or_else(
                || Target::Scene(scene_id.clone()),
                |track| {
                    Target::Cell(ClipsSlot {
                        scene_id: scene_id.clone(),
                        group_id: track.group_id.clone(),
                        track_id: track.track_id.clone(),
                    })
                },
            );
        self.scroll.scroll_to_item(next_row + 1);
        let mut offset = self.scroll.offset();
        let pixels = |value| unit(value).to_pixels(window.rem_size());
        let left = if next_col == 0 {
            pixels(12.)
        } else {
            pixels(192. + 196. * (next_col - 1) as f32)
        };
        let right = left + pixels(if next_col == 0 { 176. } else { 192. });
        let viewport = self.scroll.bounds().size.width;
        if viewport > px(0.) {
            if left + offset.x < px(0.) {
                offset.x = -left;
            } else if right + offset.x > viewport {
                offset.x = viewport - right;
            }
            self.scroll.set_offset(offset);
        }
        self.select(target, window, cx);
    }
}
