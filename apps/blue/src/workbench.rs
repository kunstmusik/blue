mod clipboard;
mod clips;
mod dock_commands;
mod dock_strip;
mod drafts;
mod evaluation;
mod frame_actions;
mod frames;
mod freeze;
mod geometry;
mod inspector;
mod libraries;
mod library_item;
mod library_transfer;
mod listeners;
mod locations;
mod movement;
mod origin;
pub(crate) mod preferences;
mod presentation;
mod preview_focus;
mod project_code;
#[cfg(test)]
mod project_code_test;
mod project_messages;
mod project_properties;
mod project_sounds;
mod rail;
pub(crate) mod registry;
use crate::style::{BlueTypography, TextRole};
use registry::PanelKey;
mod audition;
pub(crate) mod pattern_editor;
#[cfg(test)]
mod pause_audition_test;
pub(crate) mod piano_roll;
mod properties;
mod score_panel;
pub(crate) mod score_preview;
mod snap;
pub(crate) mod sound_object_editor;
#[cfg(all(feature = "visual-audit", target_os = "macos"))]
pub(crate) mod visual_audit;
use inspector::{Inspector, PaneActivity};
use score_panel::ScorePanel;
mod arrangement;
mod audio_player;
mod audio_recovery;
mod blue_live;
mod bsb;
pub(crate) mod code_repository;
pub(crate) use code_repository::install_opcode_scan;
mod console;
mod control_actions;
mod control_summary;
mod csound_tools;
mod effects;
mod file_drop;
mod file_manager;
pub(crate) mod files;
mod inspect_csd;
mod keyboard;
mod markers_panel;
mod media_tools;
mod midi;
pub(crate) use midi::{
    MidiDeviceSummary, MidiState, device_labels, discover_midi_preferences, install_midi,
    midi_activity, midi_discovery_supported, midi_state, observe_midi_service, retry_midi,
};
mod midi_import;
mod missing_audio;
mod mixer;
pub(crate) mod offline;
mod opcode_drafts;
mod opcodes;
mod orchestra;
mod osc;
mod scratch_pad;
mod soundfont_viewer;
mod undo_history;
use orchestra::Orchestra;
mod timeline;
mod track_instrument;
use timeline::Timeline;
pub(crate) mod transport;

use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::{MeterLayout, Player},
    panels::{Output, ScoreEditor},
    project::{
        Command, PlaybackCompletion, PlaybackScope, ProjectEditor, Selection, Target, Unavailable,
    },
};
use blue_data::project::{EnginePlan, ProjectOperation};
use gpui_kit::{
    component::{ActiveTheme, Theme, WindowExt, dock::*},
    prelude::FluentBuilder,
    *,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy)]
enum PaneFocus {
    TrackContainer,
    LeaveUntracked,
}

struct Pane {
    owner: WeakEntity<Workbench>,
    drag_origin: Option<NodeId>,
    floating: bool,
    key: PanelKey,
    title: &'static str,
    focus: FocusHandle,
    content: AnyView,
    focus_policy: PaneFocus,
}

impl EventEmitter<PanelEvent> for Pane {}
impl Focusable for Pane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for Pane {
    fn set_active(&mut self, active: bool, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneActivity(active));
    }

    fn panel_name(&self) -> &'static str {
        self.key.name()
    }
    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneActivity(false));
    }
    fn closable(&self, _: &App) -> bool {
        // Kit's built-in close removes a panel synchronously. Floating frames
        // must first run the owning project's draft guard.
        !self.floating && self.key.closable()
    }
}
impl Panel for Pane {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tab_title(cx)
    }
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        if self.floating {
            return None;
        }
        movement::drag_grip(self, window, cx)
    }
    fn dropdown_menu(
        &mut self,
        menu: component::menu::PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> component::menu::PopupMenu {
        self.dock_menu(menu, window, cx)
    }
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        Some(PanelControl::Toolbar)
    }
}
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .blue_text(TextRole::Body)
            .when(
                matches!(self.focus_policy, PaneFocus::TrackContainer),
                |el| el.track_focus(&self.focus),
            )
            .child(self.content.clone())
    }
}

fn pane(
    key: PanelKey,
    view: impl Into<AnyView>,
    focus_policy: PaneFocus,
    cx: &mut Context<Workbench>,
) -> Entity<Pane> {
    let owner = cx.weak_entity();
    cx.new(|cx| Pane::new(key, view, focus_policy, owner, cx))
}

impl Pane {
    fn new(
        key: PanelKey,
        view: impl Into<AnyView>,
        focus_policy: PaneFocus,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            owner,
            drag_origin: None,
            floating: false,
            key,
            title: key.title(),
            content: view.into(),
            focus: cx.focus_handle(),
            focus_policy,
        }
    }
}

enum Playback {
    SourceOnly(Entity<Source>),
    Editor(Entity<Source>, Option<PathBuf>),
    Project(Entity<ProjectEditor>),
}

// The kit stores absolute dock sizes. Keep the desired extent separate from
// its constrained projection, so a round trip never scales a rounded result.
struct DockExtent {
    placement: DockPlacement,
    desired: Pixels,
    resized_at: Option<f32>,
    applied: Option<Pixels>,
}

impl DockExtent {
    fn new(placement: DockPlacement, desired: f32) -> Self {
        Self {
            placement,
            desired: px(desired),
            resized_at: None,
            applied: None,
        }
    }
}

struct ProjectPanels {
    libraries: Option<library_item::LibraryPanels>,
    generated: Entity<Pane>,
    generation_seen: std::cell::Cell<u64>,
    generated_pending: std::cell::Cell<bool>,
    #[cfg(test)]
    generated_writes: std::cell::Cell<usize>,
    #[cfg(test)]
    generated_checks: std::cell::Cell<usize>,
    inspector: Option<Inspector>,
    score_editor: Option<ScorePanel>,
}

/// The inline owner has already validated its field and its presentation.
/// Other fields must stay recoverable until this publication succeeds.
#[derive(Clone, Copy)]
enum EditOwner<'a> {
    Project,
    TrackText,
    ProjectProperties,
    Markers,
    ScratchPad,
    MidiInput,
    BlueLive,
    Orchestra,
    Opcode,
    MixerField,
    MixerControl,
    Effect(&'a str),
}

const UNSHARED: &str = "Project Audio was turned off because this Score cannot share it.";

pub struct Workbench {
    retired: bool,
    main_window: AnyWindowHandle,
    media_tools: Option<media_tools::MediaTools>,
    consoles: Vec<(PanelKey, Entity<console::Console>)>,
    frames: frames::Frames,
    preferences: preferences::Preferences,
    extents: [DockExtent; 3],
    edge_drag: Option<movement::EdgeDrag>,
    rails: Entity<presentation::Rails>,
    preview_focus: preview_focus::PreviewFocus,
    geometry: Option<(Size<Pixels>, f32)>,
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    locations: locations::PanelLocations,
    timeline: Option<Entity<Timeline>>,
    orchestra: Option<Entity<Orchestra>>,
    opcodes: Option<Entity<opcodes::OpcodePanel>>,
    blue_live: Option<Entity<blue_live::BlueLive>>,
    markers: Option<Entity<markers_panel::MarkersPanel>>,
    scratch_pad: Option<Entity<scratch_pad::ScratchPad>>,
    midi: Option<Entity<midi::Midi>>,
    keyboard: Option<Entity<keyboard::Keyboard>>,
    mixer: Option<Entity<mixer::MixerPanel>>,
    effects: effects::Interfaces,
    track_editors: track_instrument::Interfaces,
    project_panels: Option<ProjectPanels>,
    project_properties: Option<Entity<project_properties::ProjectProperties>>,
    clips_modal: clips::ModalPresence,
    converter_draft: Option<csound_tools::ConverterDraft>,
    playback: Playback,
    player: Entity<Player>,
    /// The script permissions taken back from the project so far.
    revocations: [u32; 4],
    output: PanelId,
    pub(crate) picking: bool,
    audio_browse: Option<Arc<std::sync::atomic::AtomicBool>>,
    playhead_modes: [transport::Readout; 2],
    audio_open_pending: bool,
    missing_audio_discovery: Option<Arc<std::sync::atomic::AtomicBool>>,
    offline: Option<Arc<offline::Job>>,
    active_inspection: Option<(Arc<std::sync::atomic::AtomicBool>, [bool; 4])>,
    audio_recovered: Option<(u64, Task<()>)>,
    /// What the last tool edit could not apply to the running pass.
    tool_notice: Option<&'static str>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Drop for Workbench {
    fn drop(&mut self) {
        if let Some(token) = self.audio_browse.take() {
            token.store(true, std::sync::atomic::Ordering::Release);
        }
        self.cancel_missing_audio_discovery();
    }
}

impl Workbench {
    fn preview_range(&self, cx: &App) -> Option<blue_data::project::RenderRange> {
        self.timeline.as_ref()?.read(cx).preview_range(cx)
    }

    fn reveal_start(&self, cx: &mut App) {
        if let Some(timeline) = &self.timeline {
            timeline.update(cx, Timeline::reveal_start);
        }
    }

    pub fn new(input: Input, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_startup(input, None, window, cx)
    }

    fn new_with_startup(
        input: Input,
        startup: Option<files::Startup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let area = dock_strip::area("blue", window, cx);
        let rails = cx.new(|_| presentation::Rails::default());
        let mut center = vec![];
        let mut bottom = vec![];
        let mut right = vec![];
        let player = cx.new(|cx| {
            cx.on_app_quit(|this: &mut Player, cx| {
                this.stop();
                let jobs = this.generation.clone();
                cx.background_executor().spawn(async move {
                    // Wait for cancellation cleanup within GPUI's quit budget.
                    // The helper also watches its parent in case of abrupt exit.
                    drop(jobs.lock());
                })
            })
            .detach();
            Player::default()
        });
        let mut subscriptions = vec![Self::observe_main(
            cx,
            &player,
            window,
            |this, player, window, cx| {
                if Self::owns_window(window, cx) {
                    this.recover_audio(window, cx);
                    this.play_refused_score(window, cx);
                    if this.observe_score_follow(cx) {
                        this.sync_native_menu(window, cx);
                    }
                    // Keep one clock for all meter holds, even while a tab is
                    // hidden. Only a visible Mixer can request a repaint.
                    if let Some(mixer) = &this.mixer {
                        mixer.update(cx, |mixer, cx| mixer.update_meters(cx));
                    }
                    if let Some(orchestra) = &this.orchestra {
                        orchestra.update(cx, |view, cx| view.update_blue_x7_values(&player, cx));
                    }
                    // A background failure must not displace a sibling tab
                    // that still owns unsaved text. Output remains available.
                    if (player.read(cx).failed || player.read(cx).new_notice)
                        && !this.competing_project_draft(cx)
                        && !this.timeline_renaming(cx)
                        && !matches!(&this.playback, Playback::Project(p) if p.read(cx).pending(cx))
                    {
                        this.show_output(window, cx);
                    }
                    cx.notify();
                }
            },
        )];
        // A close approved by a prompt can bypass the direct close command.
        // Cancel on actual removal even if another handle still owns the player.
        let window_id = window.window_handle().window_id();
        let closing_player = player.downgrade();
        let owner = cx.weak_entity();
        let control_id = cx.entity_id();
        subscriptions.push(cx.on_release(move |this, cx| this.retire_project(control_id, cx)));
        subscriptions.push(cx.on_window_closed(move |cx, closed| {
            if closed == window_id
                && owner
                    .update(cx, |this, cx| this.retire_project(control_id, cx))
                    .is_err()
            {
                // A player can outlive its owning view.
                midi::retire(control_id, cx);
                crate::controls::retire(control_id, cx);
                let _ = closing_player.update(cx, |player, _| player.stop());
            }
        }));
        let mut timeline = None;
        let mut orchestra = None;
        let mut opcodes = None;
        let mut keyboard = None;
        let mut markers = None;
        let mut scratch_pad = None;
        let mut midi = None;
        let mut blue_live = None;
        let mut mixer = None;
        let mut project_panels = None;
        let mut project_properties = None;
        let clips_modal = clips::ModalPresence::default();
        missing_audio::on_open(&input, startup, window, cx);
        let playback = match input {
            Input::Project(preview) => {
                preview.identify(window, cx);
                if preview.history().is_some()
                    && let Some(path) = preview.path()
                {
                    crate::recents::record(path, cx);
                }
                let root = cx.entity_id();
                let preview = cx.new(|cx| {
                    let mut preview = *preview;
                    crate::script_permission::restore(&mut preview, cx);
                    preview.reset_draft(window, cx);
                    preview.bind_media(window.window_handle(), root, cx);
                    preview.update_recovery(cx);
                    preview
                });
                let mut timeline_pane = None;
                let mut score_editor = None;
                let (view, tab) = Self::install_markers(&preview, &mut subscriptions, window, cx);
                right.push(tab);
                markers = Some(view);

                if let Some(history) = preview.read(cx).history() {
                    let groups = history.document().keyed_score_timeline();
                    let owner = cx.weak_entity();
                    let score = cx.new(|cx| {
                        Timeline::new(preview.clone(), groups, player.clone(), owner, cx)
                    });
                    timeline = Some(score.clone());
                    let tab = pane(
                        PanelKey::Score,
                        score.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.extend(Self::bind_timeline(
                        &score,
                        tab.entity_id().into(),
                        window,
                        cx,
                    ));
                    timeline_pane = Some(tab.clone());
                    center.push(tab);
                    let owner = cx.weak_entity();
                    let view = cx
                        .new(|cx| scratch_pad::ScratchPad::new(preview.clone(), owner, window, cx));
                    let tab = pane(
                        PanelKey::ScratchPad,
                        view.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.extend(Self::bind_scratch_pad(&view, &tab, window, cx));
                    right.push(tab);
                    scratch_pad = Some(view);
                    let owner = cx.weak_entity();
                    let history_view =
                        cx.new(|cx| undo_history::UndoHistory::new(preview.clone(), owner, cx));
                    right.push(pane(
                        PanelKey::UndoHistory,
                        history_view,
                        PaneFocus::TrackContainer,
                        cx,
                    ));
                    let owner = cx.weak_entity();
                    let instruments = cx.new(|cx| Orchestra::new(preview.clone(), owner, cx));
                    let orchestra_tab = pane(
                        PanelKey::Orchestra,
                        instruments.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.extend(Self::bind_arrangement(
                        &instruments,
                        &player,
                        &orchestra_tab,
                        window,
                        cx,
                    ));
                    subscriptions.extend(Self::bind_opcodes(
                        &instruments.read(cx).opcodes.clone(),
                        &orchestra_tab,
                        PanelKey::Orchestra,
                        window,
                        cx,
                    ));
                    orchestra = Some(instruments);
                    let owner = cx.weak_entity();
                    mixer = Some(
                        cx.new(|cx| mixer::MixerPanel::new(preview.clone(), owner, &player, cx)),
                    );
                    center.push(orchestra_tab);
                    let view = cx.new(|cx| opcodes::OpcodePanel::new(preview.clone(), window, cx));
                    let tab = pane(
                        PanelKey::Opcodes,
                        view.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.extend(Self::bind_opcodes(
                        &view,
                        &tab,
                        PanelKey::Opcodes,
                        window,
                        cx,
                    ));
                    opcodes = Some(view);
                    center.push(tab);
                    let code_owner = cx.weak_entity();
                    for key in PanelKey::PROJECT_CODE {
                        let field = key.project_code().expect("a project code pane has a field");
                        let view = cx.new(|cx| {
                            project_code::ProjectCodePane::new(
                                &preview,
                                &player,
                                (key, field),
                                code_owner.clone(),
                                cx,
                            )
                        });
                        center.push(pane(key, view, PaneFocus::TrackContainer, cx));
                    }
                    let owner = cx.weak_entity();
                    let clips = cx.new(|cx| {
                        clips::Clips::new(
                            preview.clone(),
                            owner,
                            player.clone(),
                            clips_modal.clone(),
                            cx,
                        )
                    });
                    let live_owner = cx.weak_entity();
                    let live = cx.new(|cx| {
                        blue_live::BlueLive::new(
                            preview.clone(),
                            live_owner,
                            player.clone(),
                            window,
                            cx,
                        )
                    });
                    center.push(pane(
                        PanelKey::BlueLive,
                        live.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    ));
                    blue_live = Some(live);
                    center.push(pane(PanelKey::Clips, clips, PaneFocus::TrackContainer, cx));
                    let keys =
                        cx.new(|cx| keyboard::Keyboard::new(preview.clone(), player.clone(), cx));
                    keyboard = Some(keys);
                    let owner = cx.weak_entity();
                    let mapping = cx.new(|cx| {
                        midi::Midi::new(preview.clone(), owner, player.clone(), window, cx)
                    });
                    midi = Some(mapping);
                    score_editor = Some(ScorePanel::install(
                        (&preview, &player),
                        &area,
                        &rails,
                        &mut bottom,
                        &mut subscriptions,
                        window,
                        cx,
                    ));
                    subscriptions.push(Self::subscribe_main(
                        cx,
                        &preview,
                        window,
                        Self::select_project_target,
                    ));
                }
                subscriptions.push(Self::observe_main(
                    cx,
                    &preview,
                    window,
                    |this, _, window, cx| {
                        if Self::owns_window(window, cx) {
                            this.update_project_pane(window, cx);
                            this.refresh_inspector(window, cx);
                            this.update_edited(window, cx);
                            this.sync_native_menu(window, cx);
                            cx.notify();
                        }
                    },
                ));
                let owner = cx.weak_entity();
                let generated = cx.new(|cx| Self::project_pane(&preview, owner, cx));
                let first = timeline_pane.as_ref().unwrap_or(&generated);
                window.focus(&Focusable::focus_handle(first, cx), cx);
                if timeline_pane.is_none() {
                    center.push(generated.clone());
                }
                {
                    let owner = cx.weak_entity();
                    let properties = cx.new(|cx| {
                        project_properties::ProjectProperties::new(preview.clone(), owner, cx)
                    });
                    let properties_pane = pane(
                        PanelKey::ProjectProperties,
                        properties.clone(),
                        PaneFocus::TrackContainer,
                        cx,
                    );
                    subscriptions.extend(Self::bind_project_properties(
                        &properties,
                        &properties_pane,
                        window,
                        cx,
                    ));
                    center.push(properties_pane);
                    project_properties = Some(properties);
                }
                if timeline_pane.is_some() {
                    center.push(generated.clone());
                }
                let inspector = score_editor
                    .is_some()
                    .then(|| Inspector::install(&mut right, &mut subscriptions, window, cx));
                let libraries = score_editor.as_ref().map(|editor| {
                    library_item::LibraryPanels::install(
                        &preview,
                        &editor.piano_roll,
                        &mut center,
                        &mut right,
                        &mut subscriptions,
                        window,
                        cx,
                    )
                });
                project_panels = Some(ProjectPanels {
                    libraries,
                    generated,
                    generation_seen: std::cell::Cell::new(preview.read(cx).generation_revision()),
                    generated_pending: std::cell::Cell::new(true),
                    #[cfg(test)]
                    generated_writes: std::cell::Cell::new(0),
                    #[cfg(test)]
                    generated_checks: std::cell::Cell::new(0),
                    score_editor,
                    inspector,
                });
                Playback::Project(preview)
            }
            Input::Editor {
                name,
                text,
                directory,
            } => {
                crate::window_frame::set_title(window, cx, &format!("{name}  —  Blue"));
                let playable = std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("csd"));
                let source = cx.new(|cx| Source::new(name, text, window, cx));
                let focus = source.read(cx).editor.focus_handle(cx);
                window.focus(&focus, cx);
                let owner = cx.weak_entity();
                center.push(cx.new(|_| Pane {
                    owner,
                    drag_origin: None,
                    floating: false,
                    key: PanelKey::Source,
                    title: if playable { "CSD" } else { "Source" },
                    focus,
                    content: source.clone().into(),
                    focus_policy: PaneFocus::LeaveUntracked,
                }));
                if playable {
                    Playback::Editor(source, directory)
                } else {
                    Playback::SourceOnly(source)
                }
            }
        };
        if let Playback::Project(project) = &playback {
            subscriptions.push(cx.observe(project, |this, project, cx| {
                let now = project.read(cx).revocations();
                let before = std::mem::replace(&mut this.revocations, now);
                let mut ended_playback = false;
                if now != before {
                    let revoked = crate::script_permission::revoked_diff(before, now);
                    this.player.update(cx, |player, cx| {
                        if player.end_revoked(revoked) {
                            ended_playback = true;
                            cx.notify();
                        }
                    });
                    if let Some(live) = this.blue_live.clone() {
                        live.update(cx, |live, cx| live.end_revoked(now, cx));
                    }
                    if let Some(panel) = this.score_panel() {
                        panel.score_test.end_revoked(revoked);
                    }
                    if let Some(job) = &this.offline
                        && crate::script_permission::overlaps_revoked(job.runs(), revoked)
                    {
                        job.cancel();
                    }
                    if let Some((cancel, runs)) = &this.active_inspection
                        && crate::script_permission::overlaps_revoked(*runs, revoked)
                    {
                        cancel.store(true, std::sync::atomic::Ordering::Release);
                    }
                }
                if let Some(message) = project.update(cx, |p, _| p.script_notice.take()) {
                    let message = if ended_playback {
                        format!("{}\n{message}", crate::script_permission::REVOKED)
                    } else {
                        message
                    };
                    this.player
                        .update(cx, |player, cx| player.report_input(message, cx));
                }
            }));
            let project = project.clone();
            subscriptions.push(crate::settings::observe_audio_mode(cx, |this, cx| {
                this.sync_audio_hold(cx);
                cx.notify();
            }));
            if let Some(live) = &blue_live {
                subscriptions.push(cx.observe(live, |this, _, cx| this.sync_audio_hold(cx)));
            }
            subscriptions.push(
                cx.observe_global::<crate::script_permission::store::Revision>(move |_, cx| {
                    crate::script_permission::revoke_removed(&project, cx)
                }),
            );
        }
        let output = cx.new(|cx| {
            let mut output = Output::new(&player, cx);
            match &playback {
                Playback::Project(project) => output.observe_project(project, cx),
                Playback::Editor(source, _) | Playback::SourceOnly(source) => {
                    output.observe_source(source, cx)
                }
            }
            output
        });
        let output_pane = pane(
            PanelKey::Output,
            output.clone(),
            PaneFocus::LeaveUntracked,
            cx,
        );
        output_pane.update(cx, |pane, cx| pane.focus = output.read(cx).focus.clone());
        output.update(cx, |_, cx| {
            cx.subscribe(&output_pane, |output, _, activity: &PaneActivity, _| {
                if !activity.0 {
                    output.cancel_selection_drag();
                }
            })
            .detach();
        });
        let output = PanelId::from(output_pane.entity_id());
        bottom.push(output_pane);
        if let Some(view) = &mixer {
            let tab = pane(PanelKey::Mixer, view.clone(), PaneFocus::TrackContainer, cx);
            let id = tab.entity_id().into();
            subscriptions.extend(Self::bind_mixer(id, view, &tab, window, cx));
            bottom.push(tab);
        }
        if let Some(keys) = &keyboard {
            bottom.push(pane(
                PanelKey::VirtualKeyboard,
                keys.clone(),
                PaneFocus::TrackContainer,
                cx,
            ));
        }
        if let Some(mapping) = &midi {
            right.push(pane(
                PanelKey::MidiInput,
                mapping.clone(),
                PaneFocus::TrackContainer,
                cx,
            ));
        }
        let mut consoles = Vec::new();
        if let Playback::Project(project) = &playback
            && timeline.is_some()
        {
            for (key, language) in [
                (PanelKey::JavaScriptConsole, console::Language::JavaScript),
                (PanelKey::PythonConsole, console::Language::Python),
                (PanelKey::ClojureConsole, console::Language::Clojure),
            ] {
                let view =
                    cx.new(|cx| console::Console::new(language, project.clone(), window, cx));
                bottom.push(pane(key, view.clone(), PaneFocus::TrackContainer, cx));
                consoles.push((key, view));
            }
        }
        let media_tools = timeline.is_some().then(|| {
            media_tools::MediaTools::install(&mut right, &mut bottom, window.window_handle(), cx)
        });
        let groups = [
            (DockPlacement::Center, center),
            (DockPlacement::Right, right),
            (DockPlacement::Bottom, bottom),
        ];
        subscriptions.extend([
            Self::observe_main(cx, &area, window, |this, _, window, cx| {
                this.sync_collapsed_docks(cx);
                this.dock_changed(cx);
                this.show_pending_generation(window, cx);
            }),
            Self::subscribe_main(cx, &area, window, |this, _, _: &DockEvent, window, cx| {
                if Self::owns_window(window, cx) {
                    this.clean_docks(window, cx);
                    // Selecting an existing tab emits LayoutChanged without notifying the area.
                    this.show_pending_generation(window, cx);
                }
            }),
            Self::observe_main(cx, &rails, window, |this, _, window, cx| {
                this.retire_hidden_preview(cx);
                this.geometry = None;
                this.reflow(window, cx);
                this.score_panel_layout_changed(cx);
                this.show_pending_generation(window, cx);
                this.schedule_layout(cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel_edge_drag(window, cx);
                    this.check_preview_focus(window, cx);
                } else if Self::owns_window(window, cx) {
                    this.select_for_control(window.window_handle(), cx);
                    this.refresh_media(cx);
                }
            }),
            cx.observe_window_bounds(window, Self::geometry_changed),
            // A desktop can change who draws the frame.
            cx.observe_window_appearance(window, Self::geometry_changed),
            cx.observe_global_in::<Theme>(window, Self::geometry_changed),
            cx.on_focus_lost(window, |this, window, cx| {
                if Self::owns_window(window, cx) {
                    // The previous focus handle may still be alive inside a hidden dock.
                    window.focus(&this.focus, cx);
                    window.defer(cx, |window, _| window.refresh());
                }
            }),
        ]);
        if cfg!(any(target_os = "macos", test)) {
            subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
                this.sync_native_menu(window, cx);
            }));
            // The Kit root is installed after the workbench is constructed.
            cx.defer_in(window, |this, window, cx| this.sync_native_menu(window, cx));
        }
        let session_id = {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
            NEXT_SESSION.fetch_add(1, Ordering::Relaxed)
        };
        let mut effects = effects::Interfaces::default();
        effects.set_session_id(session_id);
        let mut track_editors = track_instrument::Interfaces::default();
        track_editors.set_session_id(session_id);
        subscriptions.push(cx.observe_global_in::<crate::window_layout::ResetRevision>(
            window,
            |this, window, cx| {
                if Self::owns_window(window, cx) {
                    this.apply_external_reset(window, cx);
                }
            },
        ));
        let mut this = Self {
            retired: false,
            main_window: window.window_handle(),
            media_tools,
            consoles,
            frames: Default::default(),
            preferences: Default::default(),
            extents: Self::default_extents(&playback, cx),
            geometry: None,
            edge_drag: None,
            rails,
            preview_focus: preview_focus::PreviewFocus::new(cx),
            area,
            groups,
            locations: Default::default(),
            timeline,
            orchestra,
            opcodes,
            keyboard,
            markers,
            scratch_pad,
            midi,
            blue_live,
            mixer,
            effects,
            track_editors,
            project_panels,
            project_properties,
            clips_modal,
            converter_draft: None,
            playback,
            player,
            revocations: [0; 4],
            output,
            picking: false,
            audio_browse: None,
            playhead_modes: Default::default(),
            audio_open_pending: true,
            missing_audio_discovery: None,
            offline: None,
            active_inspection: None,
            audio_recovered: None,
            tool_notice: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |this, cx| {
                    !Self::owns_window(window, cx) || this.should_close(window, cx)
                })
                .unwrap_or(true)
        });
        this.layout(window, cx);
        this.restore_preferences(window, cx);
        this.show_pending_generation(window, cx);
        // The native window can survive replacement of its Kit root. A test,
        // menu or pending prompt may still hold the retired shell.
        cx.defer_in(window, move |this, window, cx| {
            if Self::owns_window(window, cx)
                && let Some(Some(root)) = window.root::<component::Root>()
            {
                // A first project is active even before its window has focus, and
                // a project that replaces the active one takes its place.
                let host = window.window_handle();
                if window.is_window_active()
                    || !crate::controls::has_target(cx)
                    || crate::controls::targets_window(host, cx)
                {
                    this.select_for_control(host, cx);
                }
                this._subscriptions
                    .push(cx.observe_release(&root, move |this, _, cx| {
                        this.retire_project(control_id, cx);
                    }));
            }
        });
        this
    }

    // A root, the native window and the content entity can retire in any
    // order. Release live state once, including on in-place replacement.
    pub(crate) fn retire_project(&mut self, owner: EntityId, cx: &mut App) {
        if std::mem::replace(&mut self.retired, true) {
            return;
        }
        midi::retire(owner, cx);
        crate::controls::retire(owner, cx);
        self.player.update(cx, |player, _| player.stop());
        self.cancel_pending_score_test();
        self.cancel_script_prompt(cx);
        self.cancel_offline();
        self.cancel_missing_audio_discovery();
        if let Some(token) = self.audio_browse.take() {
            token.store(true, std::sync::atomic::Ordering::Release);
        }
        self.cancel_media_observation(cx);
        if let Some(orchestra) = &self.orchestra {
            orchestra.update(cx, |view, cx| view.python_test_host_changed(None, cx));
        }
        if let Some(panels) = self.library_panels() {
            panels.user.update(cx, |view, cx| view.retire(cx));
        }
        self.effects.reset(cx);
        self.track_editors.reset(cx);
        self.reset_frames(cx);
    }

    fn cancel_missing_audio_discovery(&mut self) {
        if let Some(token) = self.missing_audio_discovery.take() {
            token.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    fn reset_console(&self, panel: PanelKey, window: &mut Window, cx: &mut Context<Self>) {
        if !window.has_active_dialog(cx)
            && let Some((_, view)) = self.consoles.iter().find(|(key, _)| *key == panel)
        {
            view.update(cx, |console, cx| console.reset(cx));
        }
    }

    fn can_reset_console(&self, panel: PanelKey, cx: &App) -> bool {
        self.consoles.iter().any(|(key, view)| {
            *key == panel
                && view.read(cx).unavailable().is_none()
                && self.open_tool_window(*key, cx).is_some()
        })
    }

    fn owns_window(window: &Window, cx: &Context<Self>) -> bool {
        crate::window_content_id(window, cx) == Some(cx.entity_id())
    }

    // A detached editor can route a shortcut through the main frame while a
    // different frame still owns a modal draft. Check at command delivery.
    fn project_has_modal(&self, window: &mut Window, cx: &mut App) -> bool {
        // A window cannot be updated from inside itself, which would read as a
        // dialog when the request comes from a detached frame.
        let mut others = self.control_frames();
        others.push(self.main_window);
        others.retain(|handle| *handle != window.window_handle());
        window.has_active_dialog(cx) || Self::frame_has_modal(others, cx)
    }

    pub(crate) fn frame_has_modal(frames: Vec<AnyWindowHandle>, cx: &mut App) -> bool {
        frames.into_iter().any(|handle| {
            handle
                .update(cx, |_, sibling, cx| {
                    sibling.has_active_prompt() || sibling.has_active_dialog(cx)
                })
                .unwrap_or(true)
        })
    }

    // Reset retires floating roots in every workbench. Check peers before
    // changing any layout, without committing another project's drafts.
    fn peers_ready_for_reset(&self, cx: &mut App) -> bool {
        cx.windows()
            .into_iter()
            .filter(|handle| *handle != self.main_window)
            .all(|handle| {
                handle
                    .update(cx, |root, window, cx| {
                        let Ok(root) = root.downcast::<gpui_kit::component::Root>() else {
                            return true;
                        };
                        let Ok(peer) =
                            crate::window_content(root.read(cx), cx).downcast::<Workbench>()
                        else {
                            return true;
                        };
                        peer.update(cx, |peer, cx| {
                            !peer.frame_prompt_active(cx)
                                && !peer.project_has_modal(window, cx)
                                && !peer.library_composing(cx)
                                && !peer.project_code_composing(cx)
                                && !peer.pending_score_field(cx)
                                && !peer.competing_project_draft(cx)
                        })
                    })
                    .unwrap_or(false)
            })
    }

    fn owns_project_window(&self, window: &Window, cx: &Context<Self>) -> bool {
        Self::owns_window(window, cx)
            || self.frames.owns_content(window, cx)
            || self.owns_track_window(window, cx)
    }

    fn geometry_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Self::owns_window(window, cx) {
            self.reflow(window, cx);
        }
    }

    fn playback_checks(&self, cx: &App) -> crate::menus::PlaybackChecks {
        crate::menus::PlaybackChecks {
            follow: self.follow(cx),
            follow_on_start: self.follow_on_start(cx),
            looping: match &self.playback {
                Playback::Project(project) => project
                    .read(cx)
                    .transport()
                    .is_some_and(|t| t.patch.range.looping),
                _ => false,
            },
        }
    }

    fn sync_native_menu(&self, window: &Window, cx: &mut Context<Self>) {
        if cfg!(any(target_os = "macos", test))
            && window.is_window_active()
            && Self::owns_window(window, cx)
        {
            crate::menus::sync_native(self.playback_checks(cx), cx);
        }
    }

    // Keep each view alive across moves and resets, including its local undo stack.
    fn layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edge_drag(window, cx);
        self.reset_frames(cx);
        self.frames_changed(cx);
        self.clear_rails(cx);
        // Replacing the dock tree doesn't send deactivation to the old tab.
        if let Some(panel) = self.score_panel() {
            panel.cancel_preview(cx);
        }
        if let Some(inspector) = self
            .project_panels
            .as_mut()
            .and_then(|p| p.inspector.as_mut())
        {
            inspector.active = false;
            self.refresh_inspector(window, cx);
        }
        // A draft's initial text target is not a request to open its editor.
        let score_workspace = matches!(
            &self.playback,
            Playback::Project(p) if p.read(cx).history().is_some()
        ) && self.score_panel().is_some();
        let offer_mixer = self
            .mixer
            .as_ref()
            .is_some_and(|v| score_workspace || v.read(cx).enabled());
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            area.remove_dock(DockPlacement::Left, window, cx);
            for (placement, group) in &self.groups {
                let mut visible = group
                    .iter()
                    .filter(|pane| {
                        let key = pane.read(cx).key;
                        match key {
                            PanelKey::Generated => self.timeline.is_none(),
                            PanelKey::Mixer => offer_mixer,
                            _ => key.initial(),
                        }
                    })
                    .peekable();
                if visible.peek().is_none() {
                    area.remove_dock(*placement, window, cx);
                    continue;
                }
                let mut tabs = DockLayout::tabs();
                for pane in visible {
                    tabs = tabs.panel_view(panel_handle(pane.clone()), cx);
                }
                area.set_dock(*placement, tabs, window, cx);
            }
            for placement in [DockPlacement::Right, DockPlacement::Bottom] {
                if area.has_dock(placement) && !area.is_dock_open(placement) {
                    area.toggle_dock(placement, window, cx);
                }
            }
        });
        self.reset_locations(cx);
        if offer_mixer && let Some(pane) = self.pane_for(PanelKey::Mixer, cx) {
            self.minimize(pane.entity_id().into(), false, window, cx);
        }
        if score_workspace {
            self.default_rails(window, cx);
        }
        self.extents = Self::default_extents(&self.playback, cx);
        self.geometry = None;
        self.reflow(window, cx);
    }

    fn project_pane(
        preview: &Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Pane>,
    ) -> Pane {
        // The restored layout decides whether an editor is needed at startup.
        let mut pane = Pane::new(
            PanelKey::Generated,
            cx.new(|_| Unavailable(preview.clone())),
            PaneFocus::TrackContainer,
            owner,
            cx,
        );
        pane.title = Self::generation_title(preview.read(cx));
        pane
    }

    fn generation_title(preview: &ProjectEditor) -> &'static str {
        if preview.csd().is_none() && !preview.host_enabled() {
            "Project error"
        } else {
            PanelKey::Generated.title()
        }
    }

    fn select_project_target(
        &mut self,
        project: &Entity<ProjectEditor>,
        selection: &Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_project_window(window, cx)
            || !project.read(cx).selection_is_current(selection, cx)
        {
            return;
        }
        if !self.settle_editor_drafts(window, cx) {
            return;
        }
        if selection.apply {
            self.project_command(Command::Apply, window, cx);
            if project.read(cx).pending(cx) {
                return;
            }
        }
        if matches!(
            selection.target,
            Target::Score(_)
                | Target::PatternSource(..)
                | Target::BinRoll(..)
                | Target::LiveCell(..)
                | Target::TrackClip(_)
        ) && let Some(panels) = &self.project_panels
            && let Some(editor) = &panels.score_editor
        {
            self.show_panel(editor.id, window, cx);
        }
        let focused = self.detached_draft_editors(cx);
        let focus_target = match selection.target {
            Target::Score(_)
            | Target::PatternSource(..)
            | Target::BinRoll(..)
            | Target::LiveCell(..) => PanelKey::ScoreEditor,
            Target::Instrument(_) => PanelKey::Orchestra,
            Target::Scores(_) | Target::Object(_) | Target::TrackClip(_) => PanelKey::Score,
        };
        let owner = cx.weak_entity();
        self.in_view_window(focus_target, window, cx, |window, cx| {
            project.update(cx, |p, cx| {
                p.accept_selection(&selection.target, window, cx)
            });
            let editor = project.read(cx);
            if matches!(selection.target, Target::LiveCell(..))
                && editor.matches_target(&selection.target)
                && let Some(binding) = editor.inspected_pattern()
            {
                window.defer(cx, move |window, cx| {
                    let Some(owner) = owner.upgrade() else { return };
                    if window.has_active_dialog(cx) {
                        return;
                    }
                    let shell = owner.read(cx);
                    if shell.score_panel_in(window, cx)
                        && let Playback::Project(current) = &shell.playback
                        && current
                            .read(cx)
                            .inspected_pattern()
                            .is_some_and(|b| std::rc::Rc::ptr_eq(&b, &binding))
                        && let Some(grid) = shell.score_panel().map(|panel| panel.pattern.clone())
                    {
                        grid.update(cx, |grid, cx| grid.focus_live_grid(window, cx));
                    }
                });
            } else if matches!(
                selection.target,
                Target::PatternSource(..) | Target::BinRoll(..) | Target::LiveCell(..)
            ) && editor.matches_target(&selection.target)
                && let Some(binding) = editor.inspected_piano_roll()
            {
                // The editor can be in a floating frame. Let the tab reveal and
                // draft focus restoration finish before taking keyboard input.
                window.defer(cx, move |window, cx| {
                    let Some(owner) = owner.upgrade() else { return };
                    if window.has_active_dialog(cx) {
                        return;
                    }
                    let shell = owner.read(cx);
                    if shell.score_panel_in(window, cx)
                        && let Playback::Project(current) = &shell.playback
                        && current
                            .read(cx)
                            .inspected_piano_roll()
                            .is_some_and(|b| std::rc::Rc::ptr_eq(&b, &binding))
                        && let Some(roll) =
                            shell.score_panel().map(|panel| panel.piano_roll.clone())
                    {
                        roll.update(cx, |roll, cx| roll.focus_revealed_tab(window, cx));
                    }
                });
            }
        });
        self.restore_draft_focus(focused, window, cx);
        if matches!(selection.target, Target::Instrument(_)) {
            // Assignment changes can happen without a document revision.
            self.sync_opcodes(window, cx);
        }
        if matches!(selection.target, Target::Object(_))
            && let Some(inspector) = self
                .project_panels
                .as_ref()
                .and_then(|p| p.inspector.as_ref())
        {
            self.show_panel(inspector.id, window, cx);
            if project.read(cx).has_object_editor()
                && let Some(editor) = self.score_panel()
            {
                self.show_panel(editor.id, window, cx);
            }
            if let Some(timeline) = self.timeline.as_ref() {
                self.in_view_window(PanelKey::Score, window, cx, |window, cx| {
                    window.focus(&timeline.read(cx).surface_focus(), cx);
                });
            }
        }
    }

    // All operations pass here, including fields submitted from another
    // frame. Authority comes from the preparing owner, never the edit type.
    fn run_prepared_project_command(
        &mut self,
        cmd: Command<'_>,
        owner: EditOwner<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Playback::Project(preview) = &self.playback else {
            return false;
        };
        if let Some(message) = self.clips_form_conflict(&cmd) {
            files::alert(message, window, cx);
            return false;
        }
        if matches!(cmd, Command::Operation(..))
            && (!preview.read(cx).can_set_range(cx) || !self.allow_publication(owner, window, cx))
        {
            return false;
        }
        // A Track close keeps every other text buffer. Separate panel
        // fields with their own revision guards must finish independently.
        if matches!(cmd, Command::ApplyTrack(_)) && !self.allow_publication(owner, window, cx) {
            return false;
        }
        // The roll form owns validation feedback. Stale transport gestures
        // are ignored silently, as before.
        let alert_on_error = match &cmd {
            Command::Apply | Command::ApplyTrack(_) | Command::Save | Command::SaveAs(_) => true,
            Command::Operation(operation, _) => match operation.as_ref() {
                ProjectOperation::PianoRoll(_)
                | ProjectOperation::PatternSourcePianoRoll(_)
                | ProjectOperation::ClipsPianoRoll(_)
                | ProjectOperation::BlueLivePianoRoll(_) => !self.piano_property_draft(cx),
                ProjectOperation::Transport(_)
                | ProjectOperation::ScoreTiming(_)
                | ProjectOperation::NoteProcessors(_) => false,
                _ => true,
            },
            _ => false,
        };
        let replay = matches!(cmd, Command::Undo | Command::Redo);
        let tool = matches!(cmd, Command::Tool(_));
        let mut deferred = None;
        let focused = self.detached_draft_editors(cx);
        let changed = preview.update(cx, |p, cx| {
            p.command_with_playback(
                cmd,
                |cx, edit| {
                    self.player.update(cx, |player, cx| {
                        // A stale failure must not reopen Output on the next edit.
                        #[cfg(test)]
                        if player.follow_test_input(edit) {
                            cx.notify();
                        }
                        if player.active() || player.elapsed().is_some() {
                            let notice = player.reconcile(edit);
                            if tool {
                                deferred = notice;
                            }
                            cx.notify();
                        }
                    });
                },
                window,
                cx,
            )
        });
        if deferred.is_some() {
            self.tool_notice = deferred;
        }
        // Repaired bytes don't move the revision that the pass compiled.
        if preview.update(cx, |p, _| p.take_media_repaired()) {
            self.player.update(cx, |player, cx| {
                player.media_repaired();
                cx.notify();
            });
        }
        if changed {
            self.sync_opcodes(window, cx);
        }
        self.restore_draft_focus(focused, window, cx);
        let success = preview.read(cx).message.is_empty();
        if alert_on_error && !success && !preview.read(cx).prompt_active() {
            let message = preview.read(cx).message.clone();
            files::alert(&message, window, cx);
        }
        if changed {
            if replay && let Some(view) = &self.mixer {
                self.in_view_window(PanelKey::Mixer, window, cx, |window, cx| {
                    view.update(cx, |v, cx| v.follow_replay(window, cx));
                });
            }
            self.sync_effects(cx);
            self.sync_track_editors(window, cx);
            // Coalesced observations may skip individual undo steps. Rebind
            // now so each row transition applies exactly once.
            self.sync_score_panel(window, cx);
            self.update_project_pane(window, cx);
        }
        cx.notify();
        success
    }

    fn update_project_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Playback::Project(preview), Some(panels)) = (&self.playback, &self.project_panels) {
            let revision = preview.read(cx).generation_revision();
            if panels.generation_seen.replace(revision) == revision {
                return;
            }
            // A background tab still displays its error label.
            let title = Self::generation_title(preview.read(cx));
            if panels.generated.read(cx).title != title {
                panels.generated.update(cx, |pane, cx| {
                    pane.title = title;
                    cx.notify();
                });
            }
            panels.generated_pending.set(true);
            self.show_pending_generation(window, cx);
        }
        cx.notify();
    }

    // Only the project holds the pending result. A hidden tab accumulates
    // neither text nor callbacks, and a reveal after undo reads current state.
    fn show_pending_generation(&self, window: &mut Window, cx: &mut App) {
        let (Playback::Project(preview), Some(panels)) = (&self.playback, &self.project_panels)
        else {
            return;
        };
        let tab = &panels.generated;
        let id = tab.entity_id().into();
        if !panels.generated_pending.get() || !self.performance_panel_visible(id, cx) {
            return;
        }
        self.in_panel_window(id, window, cx, |window, cx| {
            panels.generated_pending.set(false);
            #[cfg(test)]
            panels
                .generated_checks
                .set(panels.generated_checks.get() + 1);
            let csd = preview.read(cx).csd();
            if let Some(text) = &csd {
                #[cfg(test)]
                let writes = &panels.generated_writes;
                if let Ok(source) = tab.read(cx).content.clone().downcast::<Source>() {
                    if source.read(cx).editor.read(cx).text() != text.as_ref() {
                        source.update(cx, |s, cx| s.refresh_generated(text.clone(), window, cx));
                        #[cfg(test)]
                        writes.set(writes.get() + 1);
                    }
                    return;
                }
                #[cfg(test)]
                writes.set(writes.get() + 1);
            }
            let focused = Focusable::focus_handle(tab, cx).is_focused(window);
            tab.update(cx, |pane, cx| {
                if let Some(csd) = csd {
                    let source = cx.new(|cx| Source::generated(&csd, window, cx));
                    pane.focus = source.read(cx).editor.focus_handle(cx);
                    pane.content = source.into();
                    pane.focus_policy = PaneFocus::LeaveUntracked;
                } else {
                    pane.content = cx.new(|_| Unavailable(preview.clone())).into();
                    pane.focus = cx.focus_handle();
                    pane.focus_policy = PaneFocus::TrackContainer;
                }
                cx.notify();
            });
            if focused {
                window.focus(&Focusable::focus_handle(tab, cx), cx);
            }
        });
    }

    fn refresh_media(&self, cx: &mut App) {
        if !self.player.read(cx).active()
            && let Playback::Project(project) = &self.playback
        {
            project.update(cx, |project, cx| project.refresh_media(cx));
        }
    }

    fn cancel_media_observation(&self, cx: &mut App) {
        if let Playback::Project(project) = &self.playback {
            project.update(cx, |project, _| project.cancel_media_observation());
        }
    }

    fn finish_project_playback(
        &self,
        token: &Arc<AtomicBool>,
        completion: PlaybackCompletion,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(
            &mut Player,
            Arc<EnginePlan>,
            &PlaybackScope,
            Option<MeterLayout>,
            &mut Context<Player>,
        ),
    ) {
        // Edits made while preparing do not make the result stale.
        let player = self.player.read(cx);
        let edited = player.edited_while_preparing();
        let allowed = player.score_allowed();
        let preview = match &self.playback {
            Playback::Project(preview)
                if Self::owns_window(window, cx)
                    && allowed
                    && !token.load(Ordering::Acquire)
                    && preview
                        .read(cx)
                        .playback_scope()
                        .is_some_and(|scope| match edited {
                            true => scope.same_project(&completion.scope),
                            false => scope == completion.scope,
                        })
                    && completion
                        .result
                        .as_ref()
                        .map_or(true, |plan| completion.scope.matches_plan(plan)) =>
            {
                preview
            }
            _ => {
                self.player.update(cx, |player, cx| {
                    if player.cancel_preparation(token) {
                        cx.notify();
                    }
                });
                return;
            }
        };
        let PlaybackCompletion {
            scope,
            result,
            meter_layout,
            host_channels,
            ..
        } = completion;
        let current = self.player.update(cx, |player, cx| {
            if !player.finish_preparation(token, &result) {
                return false;
            }
            if let Ok(plan) = &result {
                start(player, Arc::clone(plan), &scope, meter_layout, cx);
                if let Some(latest) = preview.read(cx).history().map(|h| h.document()) {
                    player.catch_up_edits(latest);
                }
            }
            cx.notify();
            true
        });
        if current && let Some(channels) = host_channels {
            preview.update(cx, |p, cx| {
                p.accept_render_media(channels, cx);
                // An edit since then has made this CSD stale.
                if !edited {
                    p.generated(Some(
                        result
                            .as_ref()
                            .map(|plan| plan.playback.csd_text.as_str())
                            .map_err(String::as_str),
                    ));
                }
                cx.notify();
            });
            self.update_project_pane(window, cx);
        }
    }

    fn can_toggle_playback(&self, cx: &App) -> bool {
        if self.offline.is_some() {
            return self.player.read(cx).active();
        }
        self.player.read(cx).active()
            || match &self.playback {
                Playback::SourceOnly(_) => false,
                Playback::Editor(..) => true,
                Playback::Project(preview) => preview.read(cx).transport().is_some(),
            }
    }

    fn joinable_run(&self, cx: &App) -> Option<(u64, u64)> {
        let player = self.player.read(cx);
        let status = player.clips_status()?;
        let state = status.state.as_ref()?;
        (!player.audio_bin_active()
            && !status.audition_active
            && !state.audition_active
            // A session compiled again may gain a Score.
            && (status.score_end.is_some() || self.recompiles(cx))
            && !state.score_participating
            && (state.transport == blue_host::engine::ScheduledTransport::Playing
                || (status.powered
                    && status.input.ready()
                    && state.transport == blue_host::engine::ScheduledTransport::Parked)))
            .then_some((status.run, state.run_token))
    }

    fn runtime_pause_control(&self, cx: &App) -> Option<transport::RuntimePauseControl> {
        use blue_host::engine::ScheduledTransport;
        let player = self.player.read(cx);
        if let Some(status) = player.clips_status() {
            if player.audio_bin_active() || status.audition_active {
                return None;
            }
            let state = status.state.as_ref()?;
            if state.run_token == 0 {
                return None;
            }
            let action = match state.transport {
                ScheduledTransport::Playing => transport::RuntimePauseAction::Pause,
                ScheduledTransport::Paused => transport::RuntimePauseAction::Resume,
                _ => return None,
            };
            return Some(transport::RuntimePauseControl {
                owner: transport::RuntimePauseOwner::Launcher,
                run: status.run,
                run_token: state.run_token,
                action,
                pending: player.transport_pending(),
            });
        }
        let pause = player.ordinary_pause_status()?;
        let action = if pause.paused {
            transport::RuntimePauseAction::Resume
        } else {
            transport::RuntimePauseAction::Pause
        };
        Some(transport::RuntimePauseControl {
            owner: transport::RuntimePauseOwner::Ordinary,
            run: pause.run,
            run_token: pause.run,
            action,
            pending: pause.pending.is_some(),
        })
    }

    fn control_runtime_pause(
        &mut self,
        request: transport::RuntimePauseControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::engine::{LauncherCommand, OrdinaryPauseCommand};
        if request.pending || self.runtime_pause_control(cx) != Some(request) {
            return;
        }
        let result = match request.owner {
            transport::RuntimePauseOwner::Launcher => {
                let Playback::Project(project) = &self.playback else {
                    return;
                };
                let action = match request.action {
                    transport::RuntimePauseAction::Pause => LauncherCommand::Pause,
                    transport::RuntimePauseAction::Resume => LauncherCommand::Resume,
                };
                self.player.update(cx, |player, cx| {
                    let history = project.read(cx).history().ok_or("The project closed.")?;
                    let result = player.command_clips_for(history.document(), request.run, action);
                    cx.notify();
                    result
                })
            }
            transport::RuntimePauseOwner::Ordinary => {
                let action = match request.action {
                    transport::RuntimePauseAction::Pause => OrdinaryPauseCommand::Pause,
                    transport::RuntimePauseAction::Resume => OrdinaryPauseCommand::Resume,
                };
                self.player.update(cx, |player, cx| {
                    let result = player.command_ordinary_pause(request.run, action);
                    cx.notify();
                    result.map(|()| request.run)
                })
            }
        };
        if let Err(reason) = result {
            files::alert(&reason, window, cx);
        }
    }

    fn stop_transport(&mut self, cx: &mut Context<Self>) {
        use blue_host::engine::ScheduledTransport;
        // Stop also ends an action that is waiting for permission.
        self.cancel_script_prompt(cx);
        // Stopping the transport keeps Project Audio and its input run.
        if let Some(view) = &self.blue_live {
            view.update(cx, |view, cx| view.discard_all(cx));
        }
        // Separate audition can be awaiting the worker's release of a
        // parked session. Revoke it before considering the idle fast path.
        if self.player.read(cx).audition_handoff_active() {
            self.stop_playback(cx);
            return;
        }
        if let Playback::Project(project) = &self.playback {
            let pending = self.player.read(cx).transport_pending();
            let powered_status = self
                .player
                .read(cx)
                .clips_status()
                .filter(|status| status.can_park())
                .map(|status| {
                    (
                        status.run,
                        status.audition_active,
                        status.state.as_ref().map(|state| state.transport),
                    )
                });
            if let Some((run, audition_active, transport)) = powered_status {
                if audition_active {
                    let project = project.clone();
                    if self.player.update(cx, |player, cx| {
                        let Some(history) = project.read(cx).history() else {
                            return false;
                        };
                        let queued = player
                            .command_clips_for(
                                history.document(),
                                run,
                                crate::engine::LauncherCommand::StopAudition,
                            )
                            .is_ok();
                        cx.notify();
                        queued
                    }) {
                        return;
                    }
                }
                // A session just compiled again has a Play on its way
                // before it has said anything.
                if transport.is_some() || pending {
                    if !pending && transport == Some(ScheduledTransport::Parked) {
                        return;
                    }
                    if pending
                        || matches!(
                            transport,
                            Some(
                                ScheduledTransport::Playing
                                    | ScheduledTransport::Paused
                                    | ScheduledTransport::Draining
                            )
                        )
                    {
                        let project = project.clone();
                        if self.player.update(cx, |player, cx| {
                            let Some(history) = project.read(cx).history() else {
                                return false;
                            };
                            let queued = player
                                .command_clips_for(
                                    history.document(),
                                    run,
                                    crate::engine::LauncherCommand::Park,
                                )
                                .is_ok();
                            cx.notify();
                            queued
                        }) {
                            return;
                        }
                    }
                }
            }
        }
        self.stop_playback(cx);
    }

    fn stop_playback(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| {
            player.stop();
            cx.notify();
        });
    }

    fn toggle_csd(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.offline.is_some() {
            if self.player.read(cx).active() {
                self.stop_playback(cx);
            }
            return;
        }
        // As in Electron, Pause takes the primary slot during a Clips-first run.
        // The Clips panel keeps its explicit Join Score action.
        if let Some(request) = self.runtime_pause_control(cx) {
            self.control_runtime_pause(request, window, cx);
            return;
        }
        self.user_play_or_stop(window, cx);
    }

    // Only a fresh user Play may apply local text. A permission reply, a
    // remote request, Stop and joining an existing clock must never do so.
    fn user_play_or_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.read(cx).active()
            || self.joinable_run(cx).is_some()
            || self.settle_project_text(window, cx)
        {
            self.request_play(true, window, cx);
        }
    }

    /// Whether an unapplied edit keeps the Score from joining a Clips run.
    fn join_blocked(&self, cx: &App) -> bool {
        matches!(&self.playback, Playback::Project(project) if !project.read(cx).can_set_range(cx))
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
    }

    /// The project has moved on from what the running pass was compiled from.
    fn out_of_date(&self, cx: &App) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        (self.player.read(cx)).out_of_date(project.read(cx).directory())
    }

    /// Whether joining would compile the session again. Sounding clips are
    /// never stopped for that.
    fn recompiles(&self, cx: &App) -> bool {
        self.out_of_date(cx)
            && (self.player.read(cx).clips_status())
                .and_then(|status| status.state.as_ref())
                .is_some_and(|state| {
                    state.transport == blue_host::engine::ScheduledTransport::Parked
                })
    }

    /// Whether Play would compile a Project Audio session again.
    fn restarts_audio(&self, cx: &App) -> bool {
        self.joinable_run(cx).is_some() && self.recompiles(cx)
    }

    /// A session compiled again for Play found that the Score cannot share it.
    /// End it, and play the project as Play does.
    fn play_refused_score(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.player.read(cx).score_refusal_pending() {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        // Stop, or a client giving up, leaves Project Audio on.
        let Some((run, gate)) = (self.player).update(cx, |player, _| player.take_refused_score())
        else {
            return;
        };
        // This comes by itself, so it asks nothing.
        let needs = crate::script_permission::play_needs;
        if self.offline.is_some()
            || !crate::script_permission::permitted_unattended(&project, needs, cx)
        {
            return;
        }
        self.stop_playback(cx);
        self.play_or_join(window, cx);
        self.player.update(cx, |player, cx| {
            // Preparation can finish before the next control poll. Transfer
            // authority together with the token for this exact replacement.
            player.gate_score(gate);
            player.note_replaced(run, UNSHARED);
            cx.notify();
        });
    }

    /// Ask a Clips run to play the Score too, compiling the project again
    /// first if the run no longer has it. Returns the run and the request.
    fn join_score(
        &mut self,
        run: u64,
        recall: Option<Arc<crate::engine::Recall>>,
        cx: &mut Context<Self>,
    ) -> Result<(u64, u64), String> {
        if self.join_blocked(cx) {
            return Err("Apply or discard pending project edits before joining the Score.".into());
        }
        let Playback::Project(project) = &self.playback else {
            return Err("No project is open.".into());
        };
        let project = project.clone();
        let restart = self.recompiles(cx);
        // Sounding clips keep what they compiled, so the Score joins that.
        let stale = !restart && self.out_of_date(cx);
        self.player.update(cx, |player, cx| {
            let editor = project.read(cx);
            let history = editor.history().ok_or("The project closed.")?;
            let command = crate::engine::LauncherCommand::PlayScore;
            if restart {
                let document = history.document().clone();
                let directory = editor.directory().map(std::path::Path::to_owned);
                let host = editor.host_options().unwrap_or_default();
                let jar = editor.launch_jar().map(std::path::Path::to_owned);
                cx.notify();
                return player.restart_clips(
                    document,
                    directory.as_deref(),
                    host,
                    jar.as_deref(),
                    (command, recall),
                    cx,
                );
            }
            let request = match recall {
                Some(recall) => {
                    player.command_clips_recallable(history.document(), run, command, recall)
                }
                None => player.command_clips_for(history.document(), run, command),
            }?;
            if stale {
                player.notify_clip_deferred();
            }
            Ok((run, request))
        })
    }

    fn play_or_join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request_play(false, window, cx);
    }

    fn request_play(&mut self, interactive: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((run, _)) = self.joinable_run(cx) {
            // A compile runs the project's scripts, which may have changed.
            if self.restarts_audio(cx)
                && !self.permit_scripts(
                    crate::script_permission::play_needs,
                    window,
                    cx,
                    move |shell, window, cx| {
                        if shell.restarts_audio(cx) {
                            shell.request_play(interactive, window, cx);
                        }
                    },
                )
            {
                return;
            }
            if let Playback::Project(_) = &self.playback
                && let Err(reason) = self.join_score(run, None, cx)
            {
                files::alert(&reason, window, cx);
            }
            return;
        }
        if self
            .player
            .read(cx)
            .clips_status()
            .is_some_and(|status| status.audition_active)
        {
            self.stop_transport(cx);
            return;
        }
        if self.player.read(cx).active() {
            self.stop_playback(cx);
            return;
        }
        if !self.settle_timeline_edits(window, cx) {
            return;
        }
        if !self.permit_scripts(
            crate::script_permission::play_needs,
            window,
            cx,
            move |shell, window, cx| {
                // The Play button also stops. Allowing must never do that.
                if !shell.player.read(cx).active() {
                    shell.request_play(interactive, window, cx);
                }
            },
        ) {
            return;
        }
        if let Playback::Project(preview) = &self.playback
            && let Some(snapshot) = preview.read(cx).playback_snapshot()
        {
            if snapshot.has_host() {
                preview.update(cx, |preview, cx| {
                    // Only a completed, still-current render supersedes a WAV probe.
                    // Stopping preparation must leave the independent probe alive.
                    preview.generated(None);
                    cx.notify();
                });
                self.update_project_pane(window, cx);
            }
            let token = self.player.update(cx, |player, cx| {
                cx.notify();
                player.prepare_score_request(interactive)
            });
            let cancelled = token.clone();
            let jobs = self.player.read(cx).generation.clone();
            let project = preview.clone();
            let runtime =
                crate::engine::runtime::Runtime::capture(crate::settings::runtime_preferences(cx));
            let preparation = runtime.clone();
            // The plan belongs to this, whatever is edited meanwhile.
            let compiled = snapshot.document().clone();
            // Scripts run only as approved now, whatever is edited meanwhile.
            let sample_audio = snapshot.mixer_audio();
            let needs = crate::script_permission::play_needs(&compiled);
            let host = snapshot.host().cloned().unwrap_or_default();
            let pending_runs = crate::script_permission::runs_flags(&needs, &host);
            self.player
                .update(cx, |player, _| player.note_pending_runs(pending_runs));
            let revocations = preview.read(cx).revocations();
            let worker = cx
                .background_executor()
                .spawn(async move { snapshot.compile_with_runtime(cancelled, jobs, &preparation) });
            cx.spawn_in(window, async move |shell, cx| {
                let mut completion = worker.await;
                let live = completion.live.take();
                let candidate = completion.shared_score.take();
                let mixer = completion.mixer.take();
                // A detached panel also reads the shell. Resolving the
                // entity's current window can therefore pick a child frame.
                // Complete in the project window captured by spawn_in.
                _ = cx.update(|window, cx| {
                    _ = shell.update(cx, |shell, cx| {
                        let now = project.read(cx).revocations();
                        if crate::script_permission::revoked(&needs, revocations, now) {
                            shell.player.update(cx, |player, cx| {
                                let reason = crate::script_permission::REVOKED;
                                if player.refuse_preparation(&token, reason) {
                                    cx.notify();
                                }
                            });
                            return;
                        }
                        // Clips are compiled after this, by the session.
                        let mut host = host;
                        crate::script_permission::clear_revoked(&mut host, revocations, now);
                        shell.finish_project_playback(
                            &token,
                            completion,
                            window,
                            cx,
                            |player, plan, scope, meters, cx| {
                                let mut runtime = runtime;
                                runtime.startup = player.startup_recovery().cloned();
                                let launches = compiled.has_launch_items();
                                // Score-only playback retains its scheduled note and Orchestra
                                // publishers. A Clip session cannot adopt those live writers.
                                if launches {
                                    player.start_score_with_clips(
                                        (compiled.clone(), plan, runtime),
                                        (live, candidate),
                                        (scope.directory(), host),
                                        scope.looping(),
                                        meters,
                                        cx,
                                    );
                                } else {
                                    player.start_plan(
                                        (mixer, plan, runtime),
                                        (live, candidate),
                                        (scope.directory(), sample_audio),
                                        scope.looping(),
                                        meters,
                                        cx,
                                    );
                                }
                                player.keep_transport(&compiled);
                            },
                        );
                    });
                });
            })
            .detach();
            return;
        }
        self.player.update(cx, |player, cx| match &self.playback {
            Playback::SourceOnly(_) | Playback::Project(_) => {}
            Playback::Editor(source, dir) => {
                let text = source.read(cx).editor.read(cx).value();
                player.start(&text, dir.as_deref(), cx);
            }
        });
    }

    /// Compile the committed project as Play does, off the UI thread, and
    /// send one Machine's new instruments to the running pass.
    fn apply_machine_audio(&mut self, target: String, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        // Permission replies resume later. Bind this continuation to the
        // settled version and pass, not just the placement's stable key.
        let retry = target.clone();
        let owner = project.clone();
        let Some(document) = owner.read(cx).document() else {
            return;
        };
        let id = document.document_id().to_owned();
        let revision = document.revision();
        let run = self.player.read(cx).machine_apply_run();
        if !self.permit_scripts(
            |document| document.render_script_needs(false),
            window,
            cx,
            move |shell, window, cx| {
                if matches!(&shell.playback, Playback::Project(current) if current == &owner)
                    && owner
                        .read(cx)
                        .document()
                        .is_some_and(|doc| doc.document_id() == id && doc.revision() == revision)
                    && let Some(run) = run
                    && shell
                        .player
                        .read(cx)
                        .machine_apply_run()
                        .is_some_and(|now| Arc::ptr_eq(&now, &run))
                {
                    shell.apply_machine_audio(retry, window, cx);
                }
            },
        ) {
            return;
        }
        let editor = project.read(cx);
        if editor.history().is_none() {
            return;
        }
        let Some(snapshot) = editor.playback_snapshot() else {
            return;
        };
        let document = snapshot.document();
        let Some(ticket) = self.player.update(cx, |player, cx| {
            cx.notify();
            player.begin_machine_apply(document, &target)
        }) else {
            return;
        };
        let needs = document.render_script_needs(false);
        let default_host = blue_host::Options::default();
        let runs =
            crate::script_permission::runs_flags(&needs, snapshot.host().unwrap_or(&default_host));
        let before_rev = project.read(cx).revocations();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.player.update(cx, |player, _| {
            player.register_machine_apply_cancel(ticket.request(), cancel.clone(), runs);
        });
        let run_cancelled = ticket.cancelled();
        let compile_cancel = cancel.clone();
        let worker = cx.background_executor().spawn(async move {
            if run_cancelled.load(std::sync::atomic::Ordering::Acquire) {
                return Err("Compilation cancelled".into());
            }
            snapshot.compile_plan(compile_cancel)
        });
        cx.spawn_in(window, async move |shell, cx| {
            let candidate = worker.await;
            _ = shell.update(cx, |shell, cx| {
                let now = project.read(cx).revocations();
                let revoked = crate::script_permission::overlaps_revoked(
                    runs,
                    crate::script_permission::revoked_diff(before_rev, now),
                );
                let candidate = if revoked {
                    Err(crate::script_permission::REVOKED.into())
                } else {
                    candidate
                };
                shell.player.update(cx, |player, cx| {
                    let document = project.read(cx).history().map(|h| h.document());
                    player.finish_machine_apply(ticket, document, candidate);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Whether an action that runs scripts may go on now. Otherwise the user
    /// is asked and `then` continues it.
    pub(super) fn permit_scripts(
        &mut self,
        needs: impl FnOnce(&blue_data::project::ProjectDocument) -> blue_data::project::ScriptNeeds,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        let Playback::Project(project) = &self.playback else {
            return true;
        };
        let project = project.clone();
        let shell = cx.weak_entity();
        crate::script_permission::permit(&project, needs, window, cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| then(shell, window, cx));
        })
    }

    /// An edit that the user makes in the window.
    #[cfg(test)]
    pub(crate) fn script_edit(
        &mut self,
        operation: ProjectOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.run_project_command(operation.into(), window, cx)
    }

    #[cfg(test)]
    pub(crate) fn script_project(&self) -> Option<Entity<ProjectEditor>> {
        match &self.playback {
            Playback::Project(project) => Some(project.clone()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn script_audition(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.audition_score(window, cx);
    }

    #[cfg(test)]
    pub(crate) fn script_apply_audio(
        &mut self,
        target: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_machine_audio(target, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn script_show_clips(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.activate_panel(PanelKey::Clips, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn script_messages(&self, cx: &App) -> String {
        self.player.read(cx).messages().to_string()
    }

    /// Changes whenever a pass is prepared or started.
    #[cfg(test)]
    pub(crate) fn script_epoch(&self, cx: &App) -> u64 {
        self.player.read(cx).transport_epoch()
    }

    #[cfg(test)]
    pub(crate) fn script_playing(&self, cx: &App) -> bool {
        self.player.read(cx).active()
    }

    #[cfg(test)]
    pub(crate) fn script_player(&self) -> Entity<Player> {
        self.player.clone()
    }

    pub(crate) fn script_prompt_open(&self, cx: &App) -> bool {
        matches!(&self.playback, Playback::Project(project) if project.read(cx).script_prompt_open())
    }

    /// An open prompt no longer has an action to continue.
    pub(crate) fn cancel_script_prompt(&self, cx: &mut App) {
        if let Playback::Project(project) = &self.playback {
            crate::script_permission::cancel(project, cx);
        }
    }

    fn show_output(&self, window: &mut Window, cx: &mut App) {
        self.select_output_view(false, cx);
        self.show_panel(self.output, window, cx);
    }

    fn show_panel(&self, panel: PanelId, window: &mut Window, cx: &mut App) {
        let Some(pane) = self
            .panes()
            .find(|pane| PanelId::from(pane.entity_id()) == panel)
        else {
            return;
        };
        if self.queue_reveal(panel, false) || self.reveal_floating(panel, false, cx) {
            return;
        }
        let rail = self.release_rail(panel, cx).or_else(|| {
            self.frames
                .closed_origin(panel)
                .filter(|_| locations::locate(self.area.read(cx), panel).is_none())
        });
        self.area.update(cx, |area, cx| {
            if let Some(origin) = rail {
                origin.restore(pane, area, window, cx);
            } else {
                let placement = pane.read(cx).key.placement();
                self.locations.reveal(pane, placement, area, window, cx);
            }
        });
        // Dock notifications can coalesce if another tab is selected and
        // restored before the next frame. Invalidate the hidden edit now.
        self.score_panel_layout_changed(cx);
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = match &self.playback {
            Playback::Project(project) => Some(project.read(cx)),
            _ => None,
        };
        let history = p.and_then(ProjectEditor::history);
        let pending = p.is_some_and(|p| p.pending(cx))
            || self.opcode_draft(cx)
            || self.midi_dirty(cx)
            || self.auxiliary_draft(cx);
        let editable = history.is_some();
        let can_revert = p.is_some_and(|editor| Self::can_revert(editor, cx));
        let can_cue = p.is_some_and(|p| p.transport().is_some() && p.can_prepare_edit());
        let (can_undo, can_redo) = self.history_actions(p, cx);
        let checks = self.playback_checks(cx);
        let is_project = p.is_some();
        let body = frame_actions::project_key_bindings(div(), can_undo, can_redo, window, cx);
        let area = self.area.read(cx);
        // Panels take their own files. Elsewhere only a project opens.
        file_drop::follow_external_drags(file_drop::on_files(
            self.window_commands(body, cx),
            cx,
            |_, _, _, _| {},
        ))
        .track_focus(&self.focus)
        .on_action(
            cx.listener(|this, _: &crate::OpenMissingAudioAssets, window, cx| {
                window.activate_window();
                this.show_missing_audio(window, cx);
            }),
        )
        .on_action(
            cx.listener(|this, _: &crate::OpenFTableConverter, window, cx| {
                window.activate_window();
                if !window.has_active_dialog(cx) {
                    let _ = csound_tools::converter(&mut this.converter_draft, window, cx);
                }
            }),
        )
        .on_action(cx.listener(|_, _: &crate::OpenCsoundOptions, window, cx| {
            window.activate_window();
            if !window.has_active_dialog(cx) {
                let _ = csound_tools::options(window, cx);
            }
        }))
        .on_action(cx.listener(|_, _: &crate::OpenCodeRepository, window, cx| {
            window.activate_window();
            if !window.has_active_dialog(cx) {
                let _ = code_repository::show(window, cx);
            }
        }))
        .when(
            self.can_reset_console(PanelKey::JavaScriptConsole, cx),
            |el| {
                el.on_action(
                    cx.listener(|this, _: &crate::ReinitializeJavaScript, window, cx| {
                        this.reset_console(PanelKey::JavaScriptConsole, window, cx);
                    }),
                )
            },
        )
        .when(self.can_reset_console(PanelKey::PythonConsole, cx), |el| {
            el.on_action(
                cx.listener(|this, _: &crate::ReinitializeJython, window, cx| {
                    this.reset_console(PanelKey::PythonConsole, window, cx);
                }),
            )
        })
        .on_action(cx.listener(|this, _: &crate::OpenProject, window, cx| {
            this.open_project(window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::PreviousProject, window, cx| {
            this.cycle_project(false, window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::NextProject, window, cx| {
            this.cycle_project(true, window, cx);
        }))
        .on_action(
            cx.listener(|this, action: &crate::OpenRecentProject, window, cx| {
                this.open_recent_project(action.path.clone(), window, cx);
            }),
        )
        .on_action(
            cx.listener(|this, _: &crate::ClearRecentProjects, window, cx| {
                this.clear_recent_projects(window, cx);
            }),
        )
        .on_action(cx.listener(|this, _: &crate::OpenExample, window, cx| {
            this.open_example_project(window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::ImportCsd, window, cx| {
            this.open_source(files::Request::Csd, window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::ImportOrcSco, window, cx| {
            this.open_source(files::Request::OrcSco, window, cx);
        }))
        .when(is_project, |el| {
            el.on_action(cx.listener(|this, _: &crate::ImportMidiFile, window, cx| {
                this.import_midi(window, cx);
            }))
        })
        .when(self.can_close_project(), |el| {
            el.on_action(cx.listener(|this, _: &crate::CloseProject, window, cx| {
                this.close_project(window, cx);
            }))
        })
        .on_action(cx.listener(|this, _: &crate::CloseWindow, window, cx| {
            this.close(window, cx);
        }))
        .when(can_undo, |el| {
            el.on_action(cx.listener(|this, _: &crate::UndoProject, window, cx| {
                this.project_command(Command::Undo, window, cx)
            }))
        })
        .when(can_redo, |el| {
            el.on_action(cx.listener(|this, _: &crate::RedoProject, window, cx| {
                this.project_command(Command::Redo, window, cx)
            }))
        })
        .when(can_revert, |el| {
            el.on_action(cx.listener(|this, _: &crate::RevertProject, window, cx| {
                this.revert_project(window, cx)
            }))
        })
        .when(editable, |el| {
            el.on_action(cx.listener(|this, _: &crate::SaveProject, window, cx| {
                this.project_command(Command::Save, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::SaveAsProject, window, cx| this.save_as(window, cx)),
            )
        })
        .when(self.library_panels().is_some(), |el| {
            el.on_action(
                cx.listener(|this, _: &crate::OpenEffectsLibrary, window, cx| {
                    this.open_effects_library(window, cx)
                }),
            )
        })
        .when(self.can_export_project(cx), |el| {
            el.on_action(cx.listener(|this, _: &crate::RenderToDisk, window, cx| {
                this.export_project(offline::Export::Wave, window, cx)
            }))
            .when(self.can_render_and_play(cx), |el| {
                el.on_action(cx.listener(|this, _: &crate::RenderAndPlay, window, cx| {
                    this.render_and_play(window, cx)
                }))
            })
            .on_action(cx.listener(|this, _: &crate::RenderAndOpen, window, cx| {
                this.render_and_open(window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ShowDiskCsd, window, cx| {
                this.inspect_csd(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ShowRealtimeCsd, window, cx| {
                this.inspect_csd(false, window, cx)
            }))
            .on_action(cx.listener(
                |this, _: &crate::ExportGeneratedCsd, window, cx| {
                    this.export_project(offline::Export::Csd, window, cx)
                },
            ))
        })
        .when(pending, |el| {
            el.on_action(cx.listener(|this, _: &crate::ApplyProject, window, cx| {
                this.project_command(Command::Apply, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::DiscardProject, window, cx| {
                this.project_command(Command::Discard, window, cx)
            }))
        })
        .when(self.share_source(cx).is_some(), |el| {
            el.on_action(cx.listener(|this, _: &crate::OpenBlueShare, window, cx| {
                if let Some((source, library)) = this.share_source(cx) {
                    libraries::share::open(source, Some(library), window, cx);
                }
            }))
        })
        .on_action(cx.listener(|this, _: &crate::ResetLayout, window, cx| {
            if !this.peers_ready_for_reset(cx) {
                files::alert("Finish the pending edit or dialog in the other window before resetting windows.", window, cx);
                return;
            }
            if this.settle_frame_change(window, cx) {
                this.reset_preferences(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &crate::ToggleGroupZoom, window, cx| {
            if this.dismiss_overlay_for_zoom(window, cx) {
                this.toggle_group_zoom(window, cx);
            }
        }))
        .when(area.has_dock(DockPlacement::Left), |el| {
            el.on_action(cx.listener(|this, _: &crate::ToggleLeftDock, window, cx| {
                this.toggle_edge(DockPlacement::Left, window, cx);
            }))
        })
        .when(area.has_dock(DockPlacement::Right), |el| {
            el.on_action(cx.listener(|this, _: &crate::ToggleRightDock, window, cx| {
                this.toggle_edge(DockPlacement::Right, window, cx)
            }))
        })
        .when(area.has_dock(DockPlacement::Bottom), |el| {
            el.on_action(
                cx.listener(|this, _: &crate::ToggleBottomDock, window, cx| {
                    this.toggle_edge(DockPlacement::Bottom, window, cx)
                }),
            )
        })
        .when(self.can_audition(cx), |el| {
            el.on_action(
                cx.listener(|this, _: &crate::AuditionScoreObjects, window, cx| {
                    this.audition_score(window, cx)
                }),
            )
        })
        .when(self.can_toggle_playback(cx), |el| {
            el.on_action(cx.listener(|this, _: &ToggleCsd, window, cx| this.toggle_csd(window, cx)))
        })
        .when(self.render_stop_request(cx).is_some(), |el| {
            el.on_action(
                cx.listener(|this, _: &crate::RenderStopProject, window, cx| {
                    if let Some(request) = this.render_stop_request(cx) {
                        this.render_stop(request, window, cx);
                    }
                }),
            )
        })
        .when(editable, |el| {
            el.on_action(cx.listener(|this, _: &crate::ToggleFollow, window, cx| {
                this.toggle_follow(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::ToggleFollowOnStart, window, cx| {
                    this.toggle_follow_on_start(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &crate::EditTempoMap, window, cx| {
                this.open_score_timing(timeline::TimingMap::Tempo, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::EditMeterMap, window, cx| {
                this.open_score_timing(timeline::TimingMap::Meter, window, cx)
            }))
        })
        .when(can_cue, |el| {
            use transport::Cue;
            el.on_action(
                cx.listener(|this, _: &crate::PreviousMarker, w, cx| {
                    this.cue(Cue::Previous, w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &crate::AddMarker, w, cx| this.add_marker(w, cx)))
            .on_action(cx.listener(|this, _: &crate::NextMarker, w, cx| this.cue(Cue::Next, w, cx)))
            .on_action(cx.listener(|this, _: &crate::Rewind, w, cx| this.cue(Cue::Rewind, w, cx)))
            .on_action(cx.listener(|this, _: &crate::ToggleLoop, w, cx| this.cue(Cue::Loop, w, cx)))
        })
        .size_full()
        .flex()
        .flex_col()
        .bg(cx.theme().background)
        .text_color(cx.theme().foreground)
        .when(!cfg!(target_os = "macos"), |el| {
            let preview = self.slideout(cx).and_then(|(_, _, _, pane)| {
                pane.read(cx).content.clone().downcast::<Output>().ok()
            });
            el.child(crate::menus::row_with_preview(window, cx, checks, preview))
        })
        .child(self.transport_bar(transport::Layout::new(window), cx))
        .children(self.project_messages(window, cx))
        .child(
            self.rail_layout(
                self.edge_drop_targets(
                    div()
                        .relative()
                        .min_h_0()
                        .min_w_0()
                        .flex_1()
                        .child(self.area.clone())
                        .children(self.dock_playhead(self.area.read(cx), cx)),
                    window,
                    cx,
                ),
                window,
                cx,
            ),
        )
    }
}

#[cfg(test)]
mod docking_test;
#[cfg(test)]
mod floating_test;
#[cfg(test)]
mod generated_test;

#[cfg(test)]
mod files_test;
#[cfg(test)]
mod keeps_playing_test;

#[cfg(test)]
mod mixer_test;
#[cfg(test)]
mod opcodes_test;
#[cfg(test)]
mod orchestra_test;
#[cfg(test)]
mod output_test;

#[cfg(test)]
mod score_editor_test;

#[cfg(test)]
mod transport_test;
#[cfg(test)]
mod window_frame_test;

#[cfg(test)]
mod zoom_test;
