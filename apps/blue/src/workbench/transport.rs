//! The workbench owns transport actions. Buttons and menus route to the same
//! guarded document operations, even when high zoom moves controls off the bar.
mod display;
mod midi_monitor;
pub(super) use midi_monitor::MidiMonitor;
mod readout;
pub(super) use readout::{FORMATS, Readout};
pub(super) mod format;
use super::{Command, Playback, ProjectEditor, Workbench};
use crate::engine::{LauncherCommand, LauncherStatus};
use crate::settings::{self, AudioMode};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{ProjectOperation, RenderRange, Transport};
use blue_host::engine::ScheduledTransport;
use format::PlayheadClock;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon,
        button::{Button, ButtonCustomVariant, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};

const BUTTON: f32 = 36.;
const CARD: f32 = 46.25;
const GAP: f32 = 10.;

// Determine the rows once from the effective viewport. Dock sizing and the
// actual header must agree, including after a zoom change in a short window.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    width: f32,
    height_available: f32,
}

impl Layout {
    pub(super) fn new(window: &Window) -> Self {
        Self::for_viewport(crate::window_frame::content_size(window), window.rem_size())
    }

    pub(super) fn for_viewport(size: Size<Pixels>, rem: Pixels) -> Self {
        let scale = crate::style::scale(rem);
        let width = f32::from(size.width) / scale;
        Self {
            width,
            height_available: f32::from(size.height) / scale
                - crate::style::BASE_REM * crate::menus::row_rem(size.height, rem),
        }
    }

    fn single_row(self) -> bool {
        self.width >= 1190.
    }
    // Keep both time cards centered at the single-row breakpoint. At
    // narrower widths preserve the existing compact playback essentials.
    fn midi_on_right(self) -> bool {
        self.single_row() && self.width < 1360.
    }
    fn live_row(self) -> bool {
        !self.short() && (420. ..700.).contains(&self.width)
    }
    fn short(self) -> bool {
        !self.single_row() && self.height_available < 240.
    }
    fn values_only(self) -> bool {
        !self.single_row() && self.height_available < 200.
    }
    fn card_height(self) -> f32 {
        if self.values_only() { 20.25 } else { CARD }
    }
    fn horizontal_padding(self) -> f32 {
        // Keep all four playback and mode buttons at 160 effective pixels.
        if self.width < 186. { 3. } else { 12. }
    }
    fn spacing(self) -> f32 {
        // With a third row, trim padding before the toolbar takes more
        // than a third of the available height. Keep All Notes Off visible.
        if self.values_only() {
            1.
        } else if self.short()
            || (self.live_row() && self.height_with_gap(GAP) * 3. > self.height_available)
        {
            2.
        } else {
            GAP
        }
    }
    fn height_with_gap(self, gap: f32) -> f32 {
        let mut height = 1. + 2. * gap + self.card_height();
        if !self.single_row() {
            height += gap + BUTTON;
        }
        if self.live_row() {
            height += gap + 25.;
        }
        height
    }
    fn height(self) -> f32 {
        self.height_with_gap(self.spacing())
    }
    pub(super) fn height_rem(self) -> f32 {
        crate::style::rem_value(self.height())
    }
}

enum Glyph {
    Icon(IconName),
    Follow,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RuntimePauseAction {
    Pause,
    Resume,
}

impl RuntimePauseAction {
    fn presentation(self) -> (&'static str, IconName, bool) {
        match self {
            Self::Pause => ("Pause playback", IconName::Pause, true),
            Self::Resume => ("Resume playback", IconName::Play, false),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RuntimePauseOwner {
    Launcher,
    Ordinary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RuntimePauseControl {
    pub(super) owner: RuntimePauseOwner,
    pub(super) run: u64,
    pub(super) run_token: u64,
    pub(super) action: RuntimePauseAction,
    pub(super) pending: bool,
}

impl RuntimePauseControl {
    fn permits(self, current: Option<Self>) -> bool {
        !self.pending && current == Some(self)
    }
}

fn launcher_fence(status: Option<&LauncherStatus>) -> Option<(u64, Option<u64>)> {
    status.map(|status| {
        (
            status.run,
            status.state.as_ref().map(|state| state.run_token),
        )
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RenderStopRequest {
    player: Option<u64>,
    launcher: Option<(u64, Option<u64>)>,
    action: RenderStopAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RenderStopAction {
    PlayOrJoin,
    Resume(RuntimePauseControl),
    Stop,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cue {
    Previous,
    Next,
    Rewind,
    Follow,
    Loop,
}

impl Cue {
    const NAVIGATION: [Self; 3] = [Self::Previous, Self::Next, Self::Rewind];
    const MODES: [Self; 2] = [Self::Follow, Self::Loop];

    fn button(self, selected: bool, cx: &App) -> (&'static str, &'static str, Button) {
        let (id, name, glyph) = match self {
            Self::Previous => (
                "blue-previous",
                "Previous marker",
                Glyph::Icon(IconName::SkipBack),
            ),
            Self::Next => (
                "blue-next",
                "Next marker",
                Glyph::Icon(IconName::SkipForward),
            ),
            Self::Rewind => (
                "blue-rewind",
                "Rewind to start",
                Glyph::Icon(IconName::Rewind),
            ),
            Self::Follow => ("blue-follow", "Follow playback", Glyph::Follow),
            Self::Loop => ("blue-loop", "Loop playback", Glyph::Icon(IconName::Repeat)),
        };
        let button = icon_button(name, glyph, selected, cx)
            .when(matches!(self, Self::Follow | Self::Loop), |b| {
                b.toggled(selected)
            });
        (id, name, button)
    }

    fn selected(self, p: &ProjectEditor, follow: bool) -> bool {
        match self {
            Self::Follow => follow,
            Self::Loop => p.transport().is_some_and(|t| t.patch.range.looping),
            _ => false,
        }
    }

    fn enabled(self, p: &ProjectEditor, cx: &App) -> bool {
        if p.transport().is_none() {
            return false;
        }
        if self == Self::Follow {
            return p.history().is_some();
        }
        p.can_set_range(cx)
    }
}

#[derive(Clone)]
struct AudioModeMenu {
    owner: WeakEntity<Workbench>,
    prompt: Option<u64>,
    revision: Option<u32>,
    playback: Option<u64>,
    launcher: Option<(u64, Option<u64>)>,
    mode_owned: bool,
}

impl AudioModeMenu {
    fn build(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(root) = crate::window_content_id(window, cx) else {
            return menu;
        };
        let selected = settings::audio_mode(cx);
        let mut menu = crate::menus::bounded_popup(menu, window);
        for mode in AudioMode::ALL {
            let state = self.clone();
            let id = match mode {
                AudioMode::AlwaysOn => "audio-always-on",
                AudioMode::RenderOnPlay => "audio-render-on-play",
            };
            menu = menu.item(
                crate::style::popup::identified(mode.label(), id)
                    .checked(mode == selected)
                    .on_click(move |_, window, cx| {
                        if selected == mode
                            || settings::audio_mode(cx) != selected
                            || crate::window_content_id(window, cx) != Some(root)
                        {
                            return;
                        }
                        let _ = state.owner.update(cx, |this, cx| {
                            // A preference must not start an input-only session that
                            // would block ordinary Play, or prompt for script grants.
                            if state.current(this, window, cx)
                                && let Err(error) = settings::save_audio_mode(mode, cx)
                            {
                                super::files::alert(&error, window, cx);
                            }
                        });
                    }),
            );
        }
        let hint = if self.mode_owned && selected == AudioMode::AlwaysOn {
            "Render on Play releases idle audio"
        } else {
            "Always On starts with compatible playback"
        };
        menu.separator()
            .item(crate::style::popup::item(hint).disabled(true))
    }

    fn current(&self, shell: &Workbench, window: &Window, cx: &Context<Workbench>) -> bool {
        let Playback::Project(project) = &shell.playback else {
            return false;
        };
        let editor = project.read(cx);
        let player = shell.player.read(cx);
        !shell.retired
            && shell.owns_project_window(window, cx)
            && !editor.prompt_active()
            && editor.prompt_epoch() == self.prompt
            && editor.history().map(|h| h.document().revision()) == self.revision
            && player.transport_fence() == self.playback
            && launcher_fence(player.clips_status()) == self.launcher
    }
}

struct LiveScore {
    beat: f64,
    end: f64,
    loop_range: Option<(f64, f64)>,
}

impl LiveScore {
    fn from_status(status: &LauncherStatus) -> Option<Self> {
        let state = status.state.as_ref()?;
        let end = status
            .score_end
            .filter(|end| end.is_finite() && *end > 0.)?;
        (state.score_participating
            && matches!(
                state.transport,
                ScheduledTransport::Playing | ScheduledTransport::Paused
            ))
        .then_some(Self {
            beat: state.beat,
            end,
            loop_range: state.loop_range,
        })
    }

    fn command(&self, cue: Cue, t: &Transport) -> Option<LauncherCommand> {
        let (lower, upper) = self.loop_range.map_or((0., self.end), |(lower, upper)| {
            (lower, upper.min(self.end))
        });
        let markers = t
            .markers
            .iter()
            .map(|(_, beat)| *beat)
            .filter(|beat| (lower..upper).contains(beat));
        match cue {
            Cue::Previous => markers
                .filter(|beat| *beat < self.beat)
                .max_by(f64::total_cmp)
                .or((lower < upper && self.beat > lower).then_some(lower))
                .map(LauncherCommand::Seek),
            Cue::Next => markers
                .filter(|beat| *beat > self.beat)
                .min_by(f64::total_cmp)
                .map(LauncherCommand::Seek),
            Cue::Rewind => (lower < upper).then_some(LauncherCommand::Seek(lower)),
            Cue::Loop if self.loop_range.is_some() => Some(LauncherCommand::Loop(None)),
            Cue::Loop => {
                let range = t.patch.range;
                let end = if range.end > range.start {
                    range.end.min(self.end)
                } else {
                    self.end
                };
                (range.start >= 0. && range.start < end)
                    .then_some(LauncherCommand::Loop(Some((range.start, end))))
            }
            Cue::Follow => None,
        }
    }
}

impl Workbench {
    pub(super) fn follow(&self, cx: &App) -> bool {
        self.timeline
            .as_ref()
            .map_or(matches!(self.playback, Playback::Project(_)), |timeline| {
                timeline.read(cx).follow_playhead
            })
    }

    pub(super) fn follow_on_start(&self, cx: &App) -> bool {
        crate::settings::follow_preferences(cx).1
    }

    pub(super) fn toggle_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Playback::Project(project) = &self.playback
            && Cue::Follow.enabled(project.read(cx), cx)
            && let Some(timeline) = &self.timeline
        {
            let enabled = !timeline.read(cx).follow_playhead;
            let on_start = self.follow_on_start(cx);
            if let Err(error) = crate::settings::save_follow(enabled, on_start, cx) {
                super::files::alert(&error, window, cx);
                return;
            }
            timeline.update(cx, |timeline, cx| timeline.set_follow_playhead(enabled, cx));
            self.sync_native_menu(window, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_follow_on_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (follow, on_start) = crate::settings::follow_preferences(cx);
        if let Err(error) = crate::settings::save_follow(follow, !on_start, cx) {
            super::files::alert(&error, window, cx);
            return;
        }
        self.sync_native_menu(window, cx);
        cx.notify();
    }

    pub(super) fn observe_score_follow(&self, cx: &mut Context<Self>) -> bool {
        let Some(timeline) = &self.timeline else {
            return false;
        };
        let observed = self.player.read(cx).score_follow_session();
        timeline.update(cx, |timeline, cx| {
            timeline.observe_score_follow(observed, cx)
        })
    }

    pub(super) fn render_stop_request(&self, cx: &App) -> Option<RenderStopRequest> {
        let player = self.player.read(cx);
        if !matches!(self.playback, Playback::Project(_))
            || self.offline.is_some()
            || !self.can_toggle_playback(cx)
            || player.preparing()
            || player.transport_pending()
        {
            return None;
        }
        let status = player.clips_status();
        let state = status.and_then(|status| status.state.as_ref());
        let action = if let Some(resume) = self
            .runtime_pause_control(cx)
            .filter(|request| request.action == RuntimePauseAction::Resume)
        {
            RenderStopAction::Resume(resume)
        } else if !player.active() || self.joinable_run(cx).is_some() {
            RenderStopAction::PlayOrJoin
        } else if status.is_some()
            && state.is_none_or(|state| {
                matches!(
                    state.transport,
                    ScheduledTransport::Parked | ScheduledTransport::Completed
                )
            })
        {
            // Leave startup and retirement to their existing owners. A parked
            // input-only owner has no Score to join.
            return None;
        } else {
            RenderStopAction::Stop
        };
        Some(RenderStopRequest {
            player: player.transport_fence(),
            launcher: launcher_fence(status),
            action,
        })
    }

    pub(super) fn render_stop(
        &mut self,
        request: RenderStopRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx)
            || self.project_has_modal(window, cx)
            || self.render_stop_request(cx) != Some(request)
        {
            return;
        }
        match request.action {
            RenderStopAction::PlayOrJoin => self.user_play_or_stop(window, cx),
            RenderStopAction::Resume(resume) => self.control_runtime_pause(resume, window, cx),
            RenderStopAction::Stop => self.stop_transport(cx),
        }
    }

    pub(super) fn cue(&mut self, cue: Cue, window: &mut Window, cx: &mut Context<Self>) {
        if cue != Cue::Follow
            && (self.project_has_modal(window, cx)
                || !self.settle_project_text(window, cx)
                || !self.settle_timeline_edits(window, cx))
        {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let p = project.read(cx);
        let Some(t) = p.transport() else { return };
        if !cue.enabled(p, cx) {
            return;
        }
        // A shared performance holds one immutable document revision.
        // Navigate its live clock without moving the saved render markers.
        if cue != Cue::Follow
            && let Some(status) = self.player.read(cx).clips_status()
        {
            let Some(target) = LiveScore::from_status(status).and_then(|live| live.command(cue, t))
            else {
                return;
            };
            let run = status.run;
            let outcome = self.player.update(cx, |player, cx| {
                let history = project.read(cx).history().ok_or("The project closed.")?;
                player.command_clips_for(history.document(), run, target)
            });
            if let Err(error) = outcome {
                super::files::alert(&error, window, cx);
            }
            return;
        }
        let mut patch = t.patch.clone();
        let label = match cue {
            Cue::Follow => return self.toggle_follow(window, cx),
            Cue::Loop => {
                patch.range.looping = !patch.range.looping;
                "Toggle loop playback"
            }
            Cue::Rewind => {
                if patch.range.start == 0. && patch.range.end < 0. {
                    return self.reveal_start(cx);
                }
                let project = project.clone();
                patch.range.start = 0.;
                patch.range.end = -1.;
                let expected = patch.range;
                self.project_command(
                    Command::Operation(
                        Box::new(ProjectOperation::Transport(patch)),
                        "Rewind to start",
                    ),
                    window,
                    cx,
                );
                if project
                    .read(cx)
                    .transport()
                    .is_some_and(|t| t.patch.range == expected)
                {
                    self.reveal_start(cx);
                }
                return;
            }
            Cue::Previous | Cue::Next => {
                let (Some(start), label) = (match cue {
                    Cue::Previous => (t.previous_marker(), "Move to previous marker"),
                    _ => (t.next_marker(), "Move to next marker"),
                }) else {
                    if cue == Cue::Previous {
                        self.reveal_start(cx);
                    }
                    return;
                };
                patch.range.start = start;
                if patch.range.end <= start {
                    patch.range.end = -1.;
                }
                label
            }
        };
        if self.apply_project_command(
            Command::Operation(Box::new(ProjectOperation::Transport(patch)), label),
            window,
            cx,
        ) && matches!(cue, Cue::Previous | Cue::Next)
        {
            self.reveal_start(cx);
        }
    }

    fn cue_button(&self, cue: Cue, project: Option<&ProjectEditor>, cx: &Context<Self>) -> Div {
        let launcher = self.player.read(cx).clips_status();
        let captured = launcher_fence(launcher);
        let state = launcher.and_then(|s| s.state.as_ref());
        let selected = if cue == Cue::Loop && launcher.is_some() {
            state.is_some_and(|s| s.loop_range.is_some())
        } else {
            project.is_some_and(|p| cue.selected(p, self.follow(cx)))
        };
        let enabled = project.is_some_and(|p| {
            (cue.enabled(p, cx) || (p.transport().is_some() && p.can_prepare_edit()))
                && (cue == Cue::Follow
                    || launcher.is_none_or(|status| {
                        LiveScore::from_status(status)
                            .zip(p.transport())
                            .is_some_and(|(live, t)| live.command(cue, t).is_some())
                    }))
        });
        let (id, name, button) = cue.button(selected, cx);
        let tip = if cue == Cue::Follow {
            if cfg!(target_os = "macos") {
                "Follow playback (⌘⇧F)"
            } else {
                "Follow playback (Ctrl+Shift+F)"
            }
        } else {
            name
        };
        let button = button
            .tooltip(tip)
            .on_click(cx.listener(move |s, _, window, cx| {
                if launcher_fence(s.player.read(cx).clips_status()) == captured {
                    s.cue(cue, window, cx)
                }
            }));
        control(id, button, enabled)
    }

    pub(super) fn cancel_keyboard(&self, cx: &mut App) {
        if let Some(view) = &self.keyboard {
            view.update(cx, |view, cx| view.cancel(cx));
        }
    }

    pub(super) fn sync_audio_hold(&self, cx: &App) {
        if let Some(status) = self.player.read(cx).clips_status() {
            // Blue Live can be silent between notes. Only a preference may
            // acquire a hold, but pending input can delay its release.
            let busy = self.blue_live.as_ref().is_some_and(|view| {
                let live = view.read(cx);
                live.repeat_active() || live.preparing()
            });
            status.sync_mode_hold(settings::audio_mode(cx) == AudioMode::AlwaysOn, busy);
        }
    }

    pub(super) fn power(
        &mut self,
        observed: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(run) = observed {
            if self
                .player
                .read(cx)
                .clips_status()
                .is_some_and(|s| s.run == run)
            {
                self.cancel_keyboard(cx);
                self.cancel_script_prompt(cx);
                self.stop_playback(cx);
            }
            return;
        }
        if self.offline.is_some()
            || self.player.read(cx).active()
            || !self.settle_editor_drafts(window, cx)
        {
            return;
        }
        // Refusing scripts still powers the input.
        if let Playback::Project(project) = &self.playback {
            let project = project.clone();
            let shell = cx.weak_entity();
            if !crate::script_permission::permit_or_go_on(
                &project,
                |document| document.clip_script_needs(),
                window,
                cx,
                move |window, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.start_project_audio(window, cx));
                },
            ) {
                return;
            }
        }
        self.start_project_audio(window, cx);
    }

    /// Start Project Audio with whatever the project may run now.
    pub(super) fn start_project_audio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.offline.is_some()
            || self.player.read(cx).active()
            || !self.settle_editor_drafts(window, cx)
        {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let editor = project.read(cx);
        let Some(history) = editor.history() else {
            return;
        };
        if editor.pending(cx) || self.competing_project_draft(cx) {
            super::files::alert(
                "Apply pending edits before starting Project Audio.",
                window,
                cx,
            );
            return;
        }
        let document = history.document().clone();
        let cwd = editor.directory().map(std::path::Path::to_owned);
        let host = editor.host_options().unwrap_or_default();
        let jar = editor.launch_jar().map(std::path::Path::to_owned);
        if let Err(error) = self.player.update(cx, |player, cx| {
            player.start_clips(
                document,
                cwd.as_deref(),
                host,
                jar.as_deref(),
                LauncherCommand::Power,
                cx,
            )
        }) {
            super::files::alert(&error, window, cx);
        }
    }

    fn controls(&self, layout: Layout, project: Option<&ProjectEditor>, cx: &Context<Self>) -> Div {
        let player = self.player.read(cx);
        let active = player.active();
        let playback_fence = player.transport_fence();
        let launcher = launcher_fence(player.clips_status());
        let joinable = self.joinable_run(cx);
        let runtime = self.runtime_pause_control(cx);
        let blocked = !self.can_toggle_playback(cx);
        let (label, icon, selected) = runtime.map_or_else(
            || {
                (
                    if joinable.is_some() {
                        "Join Score"
                    } else {
                        "Play"
                    },
                    IconName::Play,
                    false,
                )
            },
            |request| request.action.presentation(),
        );
        let tip = if let Some(request) = runtime {
            if request.pending {
                match request.action {
                    RuntimePauseAction::Pause => "Pausing playback…",
                    RuntimePauseAction::Resume => "Resuming playback…",
                }
            } else {
                label
            }
        } else if blocked {
            "Open a playable CSD or Blue project"
        } else if joinable.is_some() {
            "Join Score"
        } else if project.is_some_and(ProjectEditor::java_enabled) {
            "Play runs Java scripts with your permissions"
        } else if cfg!(target_os = "macos") {
            "Play (⌘R)"
        } else {
            "Play (Ctrl+R)"
        };
        let play_enabled = !blocked
            && !self.player.read(cx).transport_pending()
            && runtime.map_or(!active || joinable.is_some(), |request| !request.pending);
        // Keep one Kit button identity as the accessible label changes.
        let play = icon_button("Play", Glyph::Icon(icon), selected, cx)
            .accessibility_label(label)
            .tooltip(tip)
            .on_click(cx.listener(move |s, _, window, cx| {
                if !s.can_toggle_playback(cx)
                    || s.player.read(cx).transport_fence() != playback_fence
                    || s.joinable_run(cx) != joinable
                {
                    return;
                }
                let current = s.runtime_pause_control(cx);
                if let Some(request) = runtime {
                    if request.permits(current) {
                        s.control_runtime_pause(request, window, cx);
                    }
                } else if joinable.is_some() || (current.is_none() && !s.player.read(cx).active()) {
                    s.toggle_csd(window, cx);
                }
            }));
        let stop = icon_button("Stop playback", Glyph::Stop, false, cx).on_click(cx.listener(
            move |s, _, _, cx| {
                let player = s.player.read(cx);
                if player.active()
                    && player.transport_fence() == playback_fence
                    && launcher_fence(player.clips_status()) == launcher
                {
                    s.stop_transport(cx);
                }
            },
        ));

        let audio = (layout.width >= 354.).then(|| {
            let status = self.player.read(cx).clips_status();
            let run = status.map(|s| s.run);
            let ready = status.is_some_and(|s| s.input.ready());
            let audio = icon_button("Project Audio", Glyph::Icon(IconName::Power), ready, cx)
                .tooltip(format!(
                    "{} · {} · Right-click for playback lifetime",
                    if run.is_some() {
                        "Turn off Project Audio"
                    } else {
                        "Prepare Project Audio for live input"
                    },
                    settings::audio_mode(cx).label()
                ))
                .on_click(cx.listener(move |s, _, window, cx| {
                    if launcher_fence(s.player.read(cx).clips_status()) == launcher
                        && s.player.read(cx).transport_fence() == playback_fence
                    {
                        s.power(run, window, cx);
                    }
                }));
            let available = project.is_some_and(|p| p.history().is_some());
            let control = control("blue-audio", audio, run.is_some() || (!active && available));
            // Keep secondary click available even when primary Power is disabled.
            let Some(project) = project.filter(|_| available) else {
                return control;
            };
            let menu = AudioModeMenu {
                owner: cx.weak_entity(),
                prompt: project.prompt_epoch(),
                revision: project.history().map(|h| h.document().revision()),
                playback: playback_fence,
                launcher,
                mode_owned: status.is_some_and(|s| s.mode_hold.get().is_some()),
            };
            div().flex().flex_none().child(
                control
                    .id("audio-mode-menu")
                    .context_menu(move |popup, window, cx| menu.build(popup, window, cx)),
            )
        });
        control_row(
            layout,
            |cue| self.cue_button(cue, project, cx),
            control("blue-play", play, play_enabled),
            control("blue-stop", stop, active),
            audio,
        )
    }

    pub(super) fn machine_playhead_clock(&self, target: &str, cx: &App) -> PlayheadClock {
        if self.player.read(cx).machine_clock_active(target) {
            self.playhead_clock(cx)
        } else {
            PlayheadClock::Idle
        }
    }

    pub(super) fn playhead_clock(&self, cx: &App) -> PlayheadClock {
        let player = self.player.read(cx);
        let pass = player.pass_transport();
        if let Some(beat) = player.shared_score_beat() {
            return pass.map_or(PlayheadClock::SharedBeat(beat), |pass| {
                PlayheadClock::Sounding(beat, pass.project_seconds_at(beat))
            });
        }
        let Some(elapsed) = player.elapsed() else {
            return PlayheadClock::Idle;
        };
        pass.map_or(PlayheadClock::Elapsed(elapsed), |pass| {
            let (beat, seconds) = pass.bounded_playhead(elapsed);
            let start = pass.project_seconds_at(pass.patch.range.start);
            PlayheadClock::Sounding(beat, start + seconds)
        })
    }

    pub(super) fn all_notes_off(&self, port: &crate::engine::input::Port, cx: &mut App) {
        if self.player.read(cx).clips_status().is_some_and(|s| {
            s.input
                .lease()
                .is_some_and(|current| current.same_run(port))
        }) {
            port.all_notes_off();
            self.cancel_keyboard(cx);
            if let Some(view) = &self.blue_live {
                view.update(cx, |view, cx| view.discard_all(cx));
            }
        }
    }

    pub(super) fn transport_bar(&self, layout: Layout, cx: &Context<Self>) -> Div {
        let project = match &self.playback {
            Playback::Project(preview) => Some(preview.read(cx)),
            _ => None,
        };
        let mut controls = self.controls(layout, project, cx);
        if layout.width >= 420. && !layout.midi_on_right() {
            controls = controls.children(self.midi_monitor.clone());
        }
        let player = self.player.read(cx);
        let clock = self.playhead_clock(cx);
        let cards = display::cards(
            layout,
            project.and_then(ProjectEditor::transport),
            self.preview_range(cx),
            clock,
            self.recovery_label(cx),
            readout::Menu::new(self.playhead_modes, project, cx),
            cx,
        );
        let port = project
            .and_then(ProjectEditor::history)
            .and_then(|h| player.input_port(h.document()));
        let enabled = port.is_some();
        let mut panic = live(cx);
        if let Some(port) = port {
            panic = panic.on_click(cx.listener(move |workbench, _, _, cx| {
                workbench.all_notes_off(&port, cx);
            }));
        }
        let notes_off = control("blue-notes-off", panic, enabled);
        let right = if layout.midi_on_right() {
            div()
                .flex()
                .items_center()
                .gap(unit(6.))
                .children(self.midi_monitor.clone())
                .child(notes_off)
        } else {
            notes_off
        };
        bar(layout, controls, cards, right, cx)
    }
}

pub(crate) fn welcome_bar(window: &Window, cx: &App) -> Div {
    let layout = Layout::new(window);
    let play = icon_button("Play", Glyph::Icon(IconName::Play), false, cx);
    let stop = icon_button("Stop playback", Glyph::Stop, false, cx);
    let controls = control_row(
        layout,
        |cue| {
            // Follow is on by default, including in Electron's inactive toolbar.
            let (id, _, button) = cue.button(cue == Cue::Follow, cx);
            control(id, button, false)
        },
        control("blue-play", play, false),
        control("blue-stop", stop, false),
        None,
    );
    bar(
        layout,
        controls,
        display::welcome_cards(layout, cx),
        control("blue-notes-off", live(cx), false),
        cx,
    )
}

fn control_row(
    layout: Layout,
    cue: impl Fn(Cue) -> Div,
    play: Div,
    stop: Div,
    audio: Option<Div>,
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(if layout.width < 186. { 2. } else { 6. }))
        .when(layout.width >= 312., |row| {
            row.children(Cue::NAVIGATION.map(&cue))
        })
        .child(play.when(layout.width < 186., |b| b.mr(unit(4.))))
        .child(stop)
        .when(layout.width >= 160., |row| {
            row.children(Cue::MODES.map(&cue))
        })
        .when_some(audio, |row, audio| row.child(audio))
}

fn bar(layout: Layout, controls: Div, cards: impl IntoElement, notes_off: Div, _cx: &App) -> Div {
    let bar = div()
        .debug_selector(|| "blue-toolbar".into())
        .w_full()
        .h(unit(layout.height()))
        .flex_none()
        .flex()
        .items_center()
        .gap(unit(layout.spacing()))
        .px(unit(layout.horizontal_padding()))
        .py(unit(layout.spacing()))
        .bg(rgb(palette::SURFACE))
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE));
    if layout.single_row() {
        // Center on the window while both groups fit. Unlike Electron's
        // PlaybackControls, Blue has no empty RuntimeScoreStatus slot.
        // Keep the controls at natural width when longer timecodes need room.
        let side = || div().flex().flex_1().items_center();
        bar.child(side().child(controls))
            .child(cards)
            .child(side().justify_end().child(notes_off))
    } else {
        let mut right = Some(notes_off);
        bar.flex_col()
            .child(cards)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w_full()
                    .justify_between()
                    .child(controls)
                    .when(layout.width >= 700., |row| row.children(right.take())),
            )
            .when(layout.live_row(), |bar| {
                bar.child(div().flex().w_full().justify_end().children(right))
            })
    }
}

// Keep kit focus, keyboard and accessibility handling. The palette is shared
// by every button, including Play and Stop, per renderer/styles/index.css.
fn button(name: &'static str, selected: bool, cx: &App) -> Button {
    let accent = cx.theme().primary;
    let edge = if selected {
        accent
    } else {
        accent.opacity(0.2)
    };
    let fill = if selected {
        accent
    } else {
        rgb(palette::SURFACE_EDGE).into()
    };
    let fg = if selected {
        rgb(palette::ON_PRIMARY)
    } else {
        rgb(palette::BRIGHT)
    };
    let hover = if selected {
        rgb(palette::PRIMARY_HOVER).into()
    } else {
        accent.opacity(0.2)
    };
    let variant = ButtonCustomVariant::new(cx)
        .foreground(fg.into())
        .hover(hover)
        .active(hover);
    let b = Button::new(name)
        .custom(variant)
        .accessibility_label(name)
        .tooltip(name)
        .bg(fill)
        .text_color(fg)
        .border_1()
        .border_color(edge);
    Styled::rounded(b, unit(8.))
}

fn icon_button(name: &'static str, glyph: Glyph, selected: bool, cx: &App) -> Button {
    let b = button(name, selected, cx).size(unit(BUTTON)).px_0();
    match glyph {
        Glyph::Icon(icon) => b.child(Icon::new(icon).size(unit(16.))),
        Glyph::Follow => b.child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .blue_text(TextRole::Body)
                .font_weight(FontWeight::SEMIBOLD)
                .child("F"),
        ),
        // The 16px Lucide Square with its stroke and currentColor fill.
        Glyph::Stop => b.child(
            div()
                .size(unit(13.333))
                .rounded(unit(2.))
                .bg(rgb(palette::BRIGHT)),
        ),
    }
}

fn control(id: &'static str, button: Button, enabled: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .debug_selector(move || id.into())
        .when(!enabled, |el| el.opacity(0.4))
        .child(button.disabled(!enabled))
}

fn live(cx: &App) -> Button {
    button("All Notes Off", false, cx)
        .h(unit(25.))
        .px(unit(10.))
        .tooltip("Release all managed notes")
        .child(
            div()
                .blue_text(TextRole::Callout)
                .font_weight(FontWeight::NORMAL)
                .child(crate::style::measured("All Notes Off")),
        )
}

// Keep precise coordinates available even when card values truncate.
pub(super) fn details(t: &Transport, range: RenderRange, clock: PlayheadClock) -> Vec<String> {
    let (beat, seconds) = format::display_position(t, range.start, clock);
    let mut lines = vec![format!("Beat {beat}"), format::clock(seconds)];
    let end = if range.end > range.start {
        range.end
    } else {
        -1.
    };
    for (label, value) in [
        ("START", range.start),
        ("END", end),
        ("LENGTH", end - range.start),
    ] {
        let text = if value < 0. {
            "—".into()
        } else {
            value.to_string()
        };
        lines.push(format!("{label}  {text}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{
        Cue, IconName, LiveScore, RuntimePauseAction, RuntimePauseControl, RuntimePauseOwner,
    };
    use crate::{engine::LauncherCommand, project::ProjectEditor};

    #[test]
    fn runtime_button_uses_confirmed_state_and_rejects_stale_clicks() {
        let pause = RuntimePauseControl {
            owner: RuntimePauseOwner::Launcher,
            run: 1,
            run_token: 2,
            action: RuntimePauseAction::Pause,
            pending: false,
        };
        let resume = RuntimePauseControl {
            action: RuntimePauseAction::Resume,
            ..pause
        };
        let ordinary = RuntimePauseControl {
            owner: RuntimePauseOwner::Ordinary,
            ..pause
        };
        assert!(!pause.permits(Some(ordinary)));
        assert_eq!(
            pause.action.presentation(),
            ("Pause playback", IconName::Pause, true)
        );
        assert_eq!(
            resume.action.presentation(),
            ("Resume playback", IconName::Play, false)
        );
        for confirmed in [pause, resume] {
            assert!(confirmed.permits(Some(confirmed)));
            let pending = RuntimePauseControl {
                pending: true,
                ..confirmed
            };
            assert_eq!(
                pending.action.presentation(),
                confirmed.action.presentation()
            );
            assert!(!confirmed.permits(Some(pending)));
            assert!(!pending.permits(Some(pending)));
            assert!(!confirmed.permits(None));
            assert!(!confirmed.permits(Some(RuntimePauseControl {
                run: 3,
                ..confirmed
            })));
            assert!(!confirmed.permits(Some(RuntimePauseControl {
                run_token: 3,
                ..confirmed
            })));
        }
        assert!(!pause.permits(Some(resume)));
        assert!(!resume.permits(Some(pause)));
    }

    #[test]
    fn shared_cues_use_compiled_end_and_skip_the_exclusive_loop_endpoint() {
        let mut t = ProjectEditor::untitled().transport().unwrap().clone();
        // The authored GenericScore box is four beats. Its compiled note is one beat.
        t.score_end = 4.;
        t.patch.range.start = 0.;
        t.patch.range.end = -1.;
        t.markers = vec![
            ("outside left".into(), 0.1),
            ("first".into(), 0.5),
            ("loop end".into(), 0.75),
            ("compiled end".into(), 1.),
            ("outside right".into(), 2.),
        ];
        let live = LiveScore {
            beat: 0.75,
            end: 1.,
            loop_range: None,
        };
        assert!(matches!(
            live.command(Cue::Loop, &t),
            Some(LauncherCommand::Loop(Some((0., 1.))))
        ));
        assert!(live.command(Cue::Next, &t).is_none());
        let mut looped = LiveScore {
            beat: 0.3,
            loop_range: Some((0.25, 0.75)),
            ..live
        };
        assert!(matches!(
            looped.command(Cue::Next, &t),
            Some(LauncherCommand::Seek(0.5))
        ));
        assert!(matches!(
            looped.command(Cue::Previous, &t),
            Some(LauncherCommand::Seek(0.25))
        ));
        looped.beat = 0.5;
        assert!(looped.command(Cue::Next, &t).is_none());
        assert!(matches!(
            looped.command(Cue::Rewind, &t),
            Some(LauncherCommand::Seek(0.25))
        ));
        assert!(matches!(
            looped.command(Cue::Loop, &t),
            Some(LauncherCommand::Loop(None))
        ));
    }
}
