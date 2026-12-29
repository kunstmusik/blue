//! The application settings frame owns the defaults draft until Apply succeeds.
mod controls;
mod disk;
mod manual;
mod midi;
mod project;
mod realtime;
mod scripts;
mod store;
mod view;

#[cfg(test)]
mod tests;

pub(crate) use manual::page_url as manual_page_url;
pub(crate) use midi::{MidiPreferenceKey, MidiPreferences};
pub(crate) use project::SmpteFormatChoice;
pub(crate) use store::folder;
#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
pub(crate) use store::install_at;
#[cfg(test)]
pub(crate) use store::install_disk_output;
pub(crate) use store::{
    AudioMode, Control, Defaults, SavedKey, audio_mode, current, default_udo_style,
    follow_preferences, install, manual_url, midi_preferences, observe_audio_mode, observe_follow,
    observe_midi, read_opcode_help_from_manual, runtime_preferences, save_audio_mode, save_control,
    save_follow,
};

use controls::ControlFields;
use disk::DiskFields;
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use midi::MidiFields;
use realtime::RuntimeFields;
use store::Audio;

use crate::CloseWindow;

// A pending native open reserves the singleton before its view is built.
struct SettingsWindow(Option<AnyWindowHandle>);

impl Global for SettingsWindow {}

/// The section that a new or open Settings window should show.
struct RequestedSection(Section);

impl Global for RequestedSection {}

#[cfg(all(feature = "visual-audit", target_os = "macos"))]
pub(crate) fn audit_project_defaults(
    enabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<impl Render + use<>> {
    cx.new(|cx| {
        let mut settings = Settings::new(Defaults::default(), window, cx);
        settings.section = Section::Project;
        settings.project.secondary_ruler_enabled = enabled;
        settings.project.snap_enabled = enabled;
        settings
    })
}

#[cfg(all(feature = "visual-audit", target_os = "macos"))]
pub(crate) fn audit_midi(window: &mut Window, cx: &mut App) -> Entity<impl Render + use<>> {
    cx.new(|cx| {
        let mut settings = Settings::new(current(cx), window, cx);
        settings.section = Section::Midi;
        settings
    })
}

/// Display synthetic rows without writing permissions or opening a native window.
#[cfg(all(feature = "visual-audit", target_os = "macos"))]
pub(crate) fn audit_scripts(
    rows: Vec<crate::script_permission::store::Entry>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<impl Render + use<>> {
    cx.new(|cx| {
        let mut settings = Settings::new(current(cx), window, cx);
        settings.section = Section::Scripts;
        settings.allowed = rows;
        settings
    })
}

/// Open Settings on the Scripts page.
pub(crate) fn show_scripts(cx: &mut App) {
    show_section(Section::Scripts, cx);
}

pub(crate) fn show_midi(cx: &mut App) {
    show_section(Section::Midi, cx);
}

fn show_section(section: Section, cx: &mut App) {
    cx.set_global(RequestedSection(section));
    show(cx);
    let open = cx.try_global::<SettingsWindow>().and_then(|state| state.0);
    if let Some(handle) = open {
        let _ = handle.update(cx, |_, window, cx| {
            let view = window
                .root::<gpui_kit::component::Root>()
                .flatten()
                .and_then(|root| root.read(cx).view().clone().downcast::<Settings>().ok());
            if let Some(view) = view
                && cx.has_global::<RequestedSection>()
            {
                let section = cx.remove_global::<RequestedSection>().0;
                view.update(cx, |settings, cx| {
                    settings.section = section;
                    if section == Section::Midi {
                        settings.discover_midi(window, cx);
                    }
                    cx.notify();
                });
            }
        });
    }
}

pub(crate) fn show(cx: &mut App) {
    if let Some(state) = cx.try_global::<SettingsWindow>() {
        let Some(handle) = state.0 else {
            return;
        };
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }
    let display = cx
        .active_window()
        .and_then(|handle| handle.update(cx, |_, window, cx| window.display(cx)).ok())
        .flatten()
        .map(|display| display.id());
    let saved = crate::window_layout::window_entry(crate::window_layout::WindowKey::Settings, cx);
    let (window_bounds, display_id) = crate::window_layout::bounds::restore_window_bounds(
        saved.as_ref(),
        crate::window_layout::bounds::DEFAULT_SETTINGS_SIZE,
        crate::window_layout::bounds::MIN_SETTINGS_SIZE,
        display,
        cx,
    );
    cx.set_global(SettingsWindow(None));
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            ..Default::default()
        }),
        window_bounds: Some(window_bounds),
        display_id,
        window_min_size: Some(size(
            px(crate::window_layout::bounds::MIN_SETTINGS_SIZE[0]),
            px(crate::window_layout::bounds::MIN_SETTINGS_SIZE[1]),
        )),
        is_minimizable: false,
        ..Default::default()
    };
    let open = gpui_kit::open_window(options, cx, |window, cx| {
        let saved = current(cx);
        crate::window_frame::set_title(window, cx, "Settings");
        let view = cx.new(|cx| Settings::new(saved, window, cx));
        if view.read(cx).section == Section::Midi {
            view.update(cx, |settings, cx| settings.discover_midi(window, cx));
        }
        cx.set_global(SettingsWindow(Some(window.window_handle())));
        view
    });
    cx.spawn(async move |cx| {
        if let Err(error) = open.await {
            cx.update(|cx| {
                if cx
                    .try_global::<SettingsWindow>()
                    .is_some_and(|s| s.0.is_none())
                {
                    cx.remove_global::<SettingsWindow>();
                }
            });
            return Err(error);
        }
        Ok(())
    })
    .detach_and_log_err(cx);
}

pub(crate) fn request_close(root: AnyView, window: &mut Window, cx: &mut App) {
    if let Ok(settings) = root.downcast::<Settings>() {
        settings.update(cx, |settings, cx| settings.close(window, cx));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    General,
    #[default]
    Project,
    Playback,
    Realtime,
    Disk,
    Midi,
    Osc,
    Mcp,
    Scripts,
}

struct AudioFields {
    sample_rate: Entity<InputState>,
    ksmps: Entity<InputState>,
    channels: Entity<InputState>,
    use_zero_dbfs: bool,
    zero_dbfs: Entity<InputState>,
}

fn input(value: &str, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()))
}

fn reset_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    input.update(cx, |input, cx| {
        input.set_value(value.to_owned(), window, cx)
    });
}

impl AudioFields {
    fn new(audio: &Audio, window: &mut Window, cx: &mut App) -> Self {
        Self {
            sample_rate: input(&audio.sample_rate, window, cx),
            ksmps: input(&audio.ksmps, window, cx),
            channels: input(&audio.channels, window, cx),
            use_zero_dbfs: audio.use_zero_dbfs,
            zero_dbfs: input(&audio.zero_dbfs, window, cx),
        }
    }

    fn inputs(&self) -> [&Entity<InputState>; 4] {
        [
            &self.sample_rate,
            &self.ksmps,
            &self.channels,
            &self.zero_dbfs,
        ]
    }

    fn value(&self, cx: &App) -> Audio {
        Audio {
            sample_rate: self.sample_rate.read(cx).value().to_string(),
            ksmps: self.ksmps.read(cx).value().to_string(),
            channels: self.channels.read(cx).value().to_string(),
            use_zero_dbfs: self.use_zero_dbfs,
            zero_dbfs: self.zero_dbfs.read(cx).value().to_string(),
        }
    }

    fn reset(&mut self, audio: &Audio, window: &mut Window, cx: &mut App) {
        for (field, value) in self.inputs().into_iter().zip([
            &audio.sample_rate,
            &audio.ksmps,
            &audio.channels,
            &audio.zero_dbfs,
        ]) {
            reset_input(field, value, window, cx);
        }
        self.use_zero_dbfs = audio.use_zero_dbfs;
    }
}

struct Settings {
    section: Section,
    focus: FocusHandle,
    saved: Defaults,
    work_directory: Entity<InputState>,
    manual_url: Entity<InputState>,
    read_opcode_help_from_manual: bool,
    author: Entity<InputState>,
    mixer: bool,
    project: project::ProjectDefaults,
    follow: bool,
    follow_on_start: bool,
    project_audio_mode: AudioMode,
    realtime: AudioFields,
    disk: AudioFields,
    output: DiskFields,
    runtime: RuntimeFields,
    midi: MidiFields,
    midi_import_sound_object: bool,
    java_helper: Entity<InputState>,
    user_python_lib: Entity<InputState>,
    allowed: Vec<crate::script_permission::store::Entry>,
    controls: ControlFields,
    error: Option<String>,
    close_prompt: bool,
    layout_tracker: crate::window_layout::TopLevelTracker,
    _inputs: Vec<Subscription>,
}

impl Settings {
    fn new(saved: Defaults, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let author = input(&saved.author, window, cx);
        let work_directory = input(&saved.work_directory, window, cx);
        let manual_url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(manual::DEFAULT_MANUAL_URL)
                .default_value(saved.manual_url.clone())
        });
        let realtime = AudioFields::new(&saved.realtime, window, cx);
        let disk = AudioFields::new(&saved.disk, window, cx);
        let output = DiskFields::new(&saved.disk_output, window, cx);
        let controls = ControlFields::new(window, cx);
        let runtime = RuntimeFields::new(&saved.runtime, window, cx);
        let midi = MidiFields::new(&saved.midi);
        let java_helper = input(&saved.java_helper, window, cx);
        let user_python_lib = input(&saved.user_python_lib, window, cx);
        let mut inputs: Vec<_> = [
            &author,
            &java_helper,
            &user_python_lib,
            &work_directory,
            &manual_url,
        ]
        .into_iter()
        .chain(realtime.inputs())
        .chain(disk.inputs())
        .chain(output.inputs())
        .map(|input| {
            cx.subscribe_in(input, window, |settings, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    settings.changed(cx);
                }
            })
        })
        .collect();
        inputs.extend(runtime.inputs().into_iter().map(|input| {
            cx.subscribe_in(input, window, |settings, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    settings.runtime.invalidate();
                    settings.changed(cx);
                }
            })
        }));
        inputs.extend(controls.inputs().map(|input| {
            cx.subscribe_in(input, window, |_, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        }));
        inputs.push(observe_follow(cx, Self::refresh_saved));
        inputs.push(crate::workbench::observe_midi_service(
            cx,
            |settings: &mut Settings, cx| {
                if settings.section == Section::Midi {
                    cx.notify();
                }
            },
        ));
        inputs.push(
            cx.observe_global::<crate::script_permission::store::Revision>(|settings, cx| {
                settings.allowed = crate::script_permission::store::entries(cx);
                cx.notify();
            }),
        );
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                return true;
            }
            owner
                .update(cx, |settings, cx| settings.should_close(window, cx))
                .unwrap_or(true)
        });
        let section = if cx.has_global::<RequestedSection>() {
            cx.remove_global::<RequestedSection>().0
        } else {
            Section::default()
        };
        let layout_tracker = crate::window_layout::TopLevelTracker::new(
            crate::window_layout::WindowKey::Settings,
            crate::window_layout::bounds::DEFAULT_SETTINGS_SIZE,
            crate::window_layout::bounds::MIN_SETTINGS_SIZE,
            window,
            cx,
        );
        inputs.extend(crate::observe_top_level_window!(window, cx, layout_tracker));
        Self {
            section,
            java_helper,
            user_python_lib,
            allowed: crate::script_permission::store::entries(cx),
            focus,
            mixer: saved.mixer,
            project: saved.project.clone(),
            follow: saved.follow,
            follow_on_start: saved.follow_on_start,
            project_audio_mode: saved.project_audio_mode,
            author,
            realtime,
            disk,
            output,
            runtime,
            midi,
            midi_import_sound_object: saved.midi_import_sound_object,
            work_directory,
            manual_url,
            read_opcode_help_from_manual: saved.read_opcode_help_from_manual,
            controls,
            saved,
            error: None,
            close_prompt: false,
            layout_tracker,
            _inputs: inputs,
        }
    }

    fn draft(&self, cx: &App) -> Defaults {
        Defaults {
            author: self.author.read(cx).value().to_string(),
            mixer: self.mixer,
            follow: self.follow,
            follow_on_start: self.follow_on_start,
            project_audio_mode: self.project_audio_mode,
            realtime: self.realtime.value(cx),
            disk: self.disk.value(cx),
            disk_output: self.output.value(cx),
            runtime: self.runtime.value(cx),
            midi: self.midi.value(),
            midi_import_sound_object: self.midi_import_sound_object,
            java_helper: self.java_helper.read(cx).value().to_string(),
            user_python_lib: self.user_python_lib.read(cx).value().to_string(),
            // Control services apply at once, outside this draft.
            osc: self.saved.osc,
            mcp: self.saved.mcp,
            work_directory: self.work_directory.read(cx).value().to_string(),
            manual_url: self.manual_url.read(cx).value().to_string(),
            read_opcode_help_from_manual: self.read_opcode_help_from_manual,
            project: self.project.clone(),
        }
    }

    fn refresh_saved(&mut self, cx: &mut Context<Self>) {
        let now = current(cx);
        (self.saved.osc, self.saved.mcp) = (now.osc, now.mcp);
        if self.project_audio_mode == self.saved.project_audio_mode {
            self.project_audio_mode = now.project_audio_mode;
        }
        self.saved.project_audio_mode = now.project_audio_mode;
        self.refresh_follow(cx);
        cx.notify();
    }

    fn refresh_follow(&mut self, cx: &mut Context<Self>) {
        let (follow, on_start) = follow_preferences(cx);
        if (self.saved.follow, self.saved.follow_on_start) == (follow, on_start) {
            return;
        }
        if self.follow == self.saved.follow {
            self.follow = follow;
        }
        if self.follow_on_start == self.saved.follow_on_start {
            self.follow_on_start = on_start;
        }
        self.saved.follow = follow;
        self.saved.follow_on_start = on_start;
        cx.notify();
    }

    fn composing(&self, cx: &App) -> bool {
        [
            &self.author,
            &self.java_helper,
            &self.user_python_lib,
            &self.work_directory,
            &self.manual_url,
        ]
        .into_iter()
        .chain(self.realtime.inputs())
        .chain(self.disk.inputs())
        .chain(self.output.inputs())
        .chain(self.runtime.inputs())
        .any(|input| input.read(cx).is_composing())
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
    }

    fn reset_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let defaults = Defaults::default();
        match self.section {
            Section::General => {
                reset_input(&self.work_directory, &defaults.work_directory, window, cx);
                reset_input(&self.manual_url, &defaults.manual_url, window, cx);
                self.read_opcode_help_from_manual = defaults.read_opcode_help_from_manual;
            }
            Section::Project => {
                reset_input(&self.author, &defaults.author, window, cx);
                self.mixer = defaults.mixer;
                self.project = defaults.project;
            }
            Section::Playback => {
                self.follow = defaults.follow;
                self.follow_on_start = defaults.follow_on_start;
            }
            Section::Realtime => {
                self.project_audio_mode = defaults.project_audio_mode;
                self.realtime.reset(&defaults.realtime, window, cx);
                self.runtime.reset(&defaults.runtime, window, cx);
            }
            Section::Midi => {
                self.midi.reset(&defaults.midi);
                self.midi_import_sound_object = defaults.midi_import_sound_object;
            }
            Section::Disk => {
                self.disk.reset(&defaults.disk, window, cx);
                self.output.reset(&defaults.disk_output, window, cx);
            }
            Section::Scripts => {
                reset_input(&self.java_helper, &defaults.java_helper, window, cx);
                reset_input(&self.user_python_lib, &defaults.user_python_lib, window, cx);
            }
            Section::Osc | Section::Mcp => return,
        }
        self.changed(cx);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        reset_input(&self.author, &self.saved.author, window, cx);
        self.mixer = self.saved.mixer;
        self.project = self.saved.project.clone();
        self.follow = self.saved.follow;
        self.follow_on_start = self.saved.follow_on_start;
        self.project_audio_mode = self.saved.project_audio_mode;
        self.realtime.reset(&self.saved.realtime, window, cx);
        self.disk.reset(&self.saved.disk, window, cx);
        self.output.reset(&self.saved.disk_output, window, cx);
        self.runtime.reset(&self.saved.runtime, window, cx);
        self.midi.reset(&self.saved.midi);
        self.midi_import_sound_object = self.saved.midi_import_sound_object;
        reset_input(&self.java_helper, &self.saved.java_helper, window, cx);
        reset_input(
            &self.user_python_lib,
            &self.saved.user_python_lib,
            window,
            cx,
        );
        reset_input(&self.work_directory, &self.saved.work_directory, window, cx);
        reset_input(&self.manual_url, &self.saved.manual_url, window, cx);
        self.read_opcode_help_from_manual = self.saved.read_opcode_help_from_manual;
        self.changed(cx);
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.composing(cx) {
            self.error = Some("Finish composing text before applying settings.".into());
            cx.notify();
            return false;
        }
        let draft = self.draft(cx);
        self.error = if draft == self.saved {
            None
        } else {
            match store::save(&draft, cx) {
                Ok(()) => {
                    self.saved = current(cx);
                    if draft != self.saved {
                        self.cancel(window, cx);
                    }
                    None
                }
                Err(error) => Some(error),
            }
        };
        cx.notify();
        self.error.is_none()
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.close_prompt {
            return false;
        }
        let draft = self.draft(cx);
        if draft == self.saved && !self.composing(cx) {
            return true;
        }
        self.close_prompt = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            "Apply changes to Settings before closing?",
            Some("You can apply the draft, discard it, or continue editing."),
            &["Apply", "Discard", "Cancel"],
            cx,
        );
        let owner = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let answer = answer.await;
                let _ = cx.update(|window, cx| {
                    if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                        return;
                    }
                    let _ = owner.update(cx, |settings, cx| {
                        settings.close_prompt = false;
                        if settings.draft(cx) == draft
                            && match answer {
                                Ok(0) => settings.apply(window, cx),
                                Ok(1) => true,
                                _ => false,
                            }
                        {
                            window.remove_window();
                        }
                    });
                });
            })
            .detach();
        false
    }
}
