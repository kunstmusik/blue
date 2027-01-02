//! Panel identity belongs to a workbench. Titles can change,
//! and GPUI entity IDs are only meaningful for the current app process.
use super::{Pane, Playback, Workbench, locations::PanelLocations};
use blue_data::project::ProjectCodeField;
use gpui_kit::{
    component::{
        WindowExt,
        dock::{DockPlacement, PanelId},
    },
    *,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum PanelKey {
    Score,
    Orchestra,
    Opcodes,
    Tables,
    GlobalOrchestra,
    GlobalScore,
    ProjectProperties,
    BlueLive,
    Clips,
    ScratchPad,
    Markers,
    UndoHistory,
    AudioPlayer,
    SoundFontViewer,
    FileManager,
    MidiInput,
    VirtualKeyboard,
    Source,
    Properties,
    ScoreEditor,
    Output,
    Mixer,
    Libraries,
    ProjectSounds,
    JavaScriptConsole,
    PythonConsole,
    ClojureConsole,
    LibraryItem,
}

impl PanelKey {
    pub(crate) const ALL: [Self; 28] = [
        Self::Score,
        Self::Orchestra,
        Self::Opcodes,
        Self::Tables,
        Self::GlobalOrchestra,
        Self::GlobalScore,
        Self::ProjectProperties,
        Self::BlueLive,
        Self::Clips,
        Self::Source,
        Self::ScratchPad,
        Self::Properties,
        Self::ScoreEditor,
        Self::Output,
        Self::Mixer,
        Self::Libraries,
        Self::AudioPlayer,
        Self::SoundFontViewer,
        Self::Markers,
        Self::UndoHistory,
        Self::MidiInput,
        Self::VirtualKeyboard,
        Self::FileManager,
        Self::ProjectSounds,
        Self::JavaScriptConsole,
        Self::PythonConsole,
        Self::ClojureConsole,
        Self::LibraryItem,
    ];

    pub(super) const PROJECT_CODE: [Self; 3] =
        [Self::Tables, Self::GlobalOrchestra, Self::GlobalScore];

    pub(super) fn project_code(self) -> Option<ProjectCodeField> {
        Some(match self {
            Self::Tables => ProjectCodeField::Tables,
            Self::GlobalOrchestra => ProjectCodeField::GlobalOrchestra,
            Self::GlobalScore => ProjectCodeField::GlobalScore,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Score => "ScoreTopComponent",
            Self::Orchestra => "OrchestraTopComponent",
            Self::Opcodes => "UserDefinedOpcodeTopComponent",
            Self::Tables => "TablesTopComponent",
            Self::GlobalOrchestra => "GlobalOrchestraTopComponent",
            Self::GlobalScore => "GlobalScoreTopComponent",
            Self::ProjectProperties => "ProjectPropertiesTopComponent",
            Self::BlueLive => "BlueLiveTopComponent",
            Self::Clips => "ClipsTopComponent",
            Self::ScratchPad => "ScratchPadTopComponent",
            Self::JavaScriptConsole => "JavaScriptConsoleTopComponent",
            Self::PythonConsole => "JythonConsoleTopComponent",
            Self::ClojureConsole => "ClojureConsoleTopComponent",
            Self::AudioPlayer => "AudioFilePlayerTopComponent",
            Self::SoundFontViewer => "SoundFontViewerTopComponent",
            Self::FileManager => "BlueFileManagerTopComponent",
            Self::Markers => "MarkersTopComponent",
            Self::UndoHistory => "UndoHistoryTopComponent",
            Self::MidiInput => "MidiInputPanelTopComponent",
            Self::VirtualKeyboard => "VirtualKeyboardTopComponent",
            Self::Source => "Source",
            Self::Properties => "SoundObjectPropertiesTopComponent",
            Self::ScoreEditor => "ScoreObjectEditorTopComponent",
            Self::Output => "OutputTopComponent",
            Self::Mixer => "MixerTopComponent",
            Self::Libraries => "LibrariesTopComponent",
            Self::ProjectSounds => "SoundObjectLibraryTopComponent",
            Self::LibraryItem => "LibraryItem",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Score => "Score",
            Self::Orchestra => "Orchestra",
            Self::Opcodes => "UDOs",
            Self::Tables => "Tables",
            Self::GlobalOrchestra => "Global Orchestra",
            Self::GlobalScore => "Global Score",
            Self::ProjectProperties => "Project Properties",
            Self::BlueLive => "Blue Live",
            Self::Clips => "Clips",
            Self::ScratchPad => "Scratch Pad",
            Self::JavaScriptConsole => "JavaScript Console",
            Self::PythonConsole => "Python Console",
            Self::ClojureConsole => "Clojure REPL",
            Self::AudioPlayer => "Audio File Player",
            Self::SoundFontViewer => "SoundFont Viewer",
            Self::FileManager => "File Manager",
            Self::Markers => "Markers",
            Self::UndoHistory => "Undo History",
            Self::MidiInput => "MIDI Mapping",
            Self::VirtualKeyboard => "Virtual Keyboard",
            Self::Source => "Source",
            Self::Properties => "Score Object Properties",
            Self::ScoreEditor => "Score Object Editor",
            Self::Output => "Output",
            Self::Mixer => "Mixer",
            Self::Libraries => "Libraries",
            Self::ProjectSounds => "Project SoundObjects",
            Self::LibraryItem => "Library Item",
        }
    }

    pub(super) fn rail_label(self) -> &'static str {
        match self {
            Self::Properties => "Properties",
            Self::ScoreEditor => "Score Editor",
            Self::ProjectSounds => "SoundObjects",
            Self::AudioPlayer => "Audio Player",
            Self::FileManager => "Files",
            Self::JavaScriptConsole => "JS Console",
            _ => self.title(),
        }
    }

    pub(super) fn placement(self) -> DockPlacement {
        match self {
            Self::Score
            | Self::Orchestra
            | Self::Opcodes
            | Self::Tables
            | Self::GlobalOrchestra
            | Self::GlobalScore
            | Self::ProjectProperties
            | Self::BlueLive
            | Self::Clips
            | Self::LibraryItem
            | Self::Source => DockPlacement::Center,
            Self::ScratchPad
            | Self::AudioPlayer
            | Self::SoundFontViewer
            | Self::Markers
            | Self::UndoHistory
            | Self::MidiInput
            | Self::Properties
            | Self::Libraries
            | Self::ProjectSounds => DockPlacement::Right,
            Self::FileManager
            | Self::JavaScriptConsole
            | Self::PythonConsole
            | Self::ClojureConsole
            | Self::VirtualKeyboard
            | Self::ScoreEditor
            | Self::Output
            | Self::Mixer => DockPlacement::Bottom,
        }
    }

    pub(crate) fn menu_group(self) -> &'static str {
        if matches!(
            self,
            Self::JavaScriptConsole | Self::PythonConsole | Self::ClojureConsole
        ) {
            return "REPL";
        }
        match self.placement() {
            DockPlacement::Center => "Editors",
            DockPlacement::Left | DockPlacement::Right => "Properties",
            DockPlacement::Bottom => "Output",
        }
    }

    pub(super) fn initial(self) -> bool {
        !matches!(
            self,
            Self::Orchestra
                | Self::Opcodes
                | Self::Tables
                | Self::GlobalOrchestra
                | Self::GlobalScore
                | Self::BlueLive
                | Self::Clips
                | Self::Properties
                | Self::Mixer
                | Self::AudioPlayer
                | Self::SoundFontViewer
                | Self::FileManager
                | Self::JavaScriptConsole
                | Self::PythonConsole
                | Self::ClojureConsole
                | Self::ScratchPad
                | Self::Markers
                | Self::UndoHistory
                | Self::MidiInput
                | Self::VirtualKeyboard
                | Self::Libraries
                | Self::ProjectSounds
                | Self::LibraryItem
        )
    }

    // Standalone buffers are the window's document. Only the guarded window
    // command should dismiss them. Project panels can always be reattached.
    pub(super) fn closable(self) -> bool {
        self != Self::Source
    }

    pub(crate) fn shortcut(self) -> Option<&'static str> {
        let mac = cfg!(target_os = "macos");
        Some(match self {
            Self::Score => {
                if mac {
                    "cmd-1"
                } else {
                    "ctrl-1"
                }
            }
            Self::Orchestra => {
                if mac {
                    "cmd-2"
                } else {
                    "ctrl-2"
                }
            }
            Self::Opcodes => {
                if mac {
                    "cmd-3"
                } else {
                    "ctrl-3"
                }
            }
            Self::Tables => {
                if mac {
                    "cmd-4"
                } else {
                    "ctrl-4"
                }
            }
            Self::GlobalOrchestra => {
                if mac {
                    "cmd-5"
                } else {
                    "ctrl-5"
                }
            }
            Self::GlobalScore => {
                if mac {
                    "cmd-6"
                } else {
                    "ctrl-6"
                }
            }
            Self::ProjectProperties => {
                if mac {
                    "cmd-7"
                } else {
                    "ctrl-7"
                }
            }
            Self::BlueLive => {
                if mac {
                    "cmd-8"
                } else {
                    "ctrl-8"
                }
            }
            Self::Properties => "f3",
            Self::ProjectSounds => "f4",
            Self::Markers => "shift-f4",
            Self::ScratchPad => "f5",
            Self::AudioPlayer => "f6",
            Self::ScoreEditor => {
                if mac {
                    "cmd-shift-e"
                } else {
                    "ctrl-shift-e"
                }
            }
            Self::Mixer => "shift-f5",
            Self::Output => {
                if mac {
                    "cmd-shift-o"
                } else {
                    "ctrl-shift-o"
                }
            }
            Self::Clips
            | Self::SoundFontViewer
            | Self::FileManager
            | Self::JavaScriptConsole
            | Self::PythonConsole
            | Self::ClojureConsole
            | Self::UndoHistory
            | Self::MidiInput
            | Self::VirtualKeyboard
            | Self::Source
            | Self::Libraries
            | Self::LibraryItem => {
                return None;
            }
        })
    }

    pub(crate) fn action(self) -> Box<dyn Action> {
        match self {
            Self::Score => Box::new(crate::ShowScore),
            Self::Orchestra => Box::new(crate::ShowOrchestra),
            Self::Opcodes => Box::new(crate::ShowOpcodes),
            Self::Tables => Box::new(crate::ShowTables),
            Self::GlobalOrchestra => Box::new(crate::ShowGlobalOrchestra),
            Self::GlobalScore => Box::new(crate::ShowGlobalScore),
            Self::Source => Box::new(crate::ShowSource),
            Self::ProjectProperties => Box::new(crate::ShowProjectProperties),
            Self::BlueLive => Box::new(crate::ShowBlueLive),
            Self::Clips => Box::new(crate::ShowClips),
            Self::ScratchPad => Box::new(crate::ShowScratchPad),
            Self::FileManager => Box::new(crate::ShowFileManager),
            Self::JavaScriptConsole => Box::new(crate::ShowJavaScriptConsole),
            Self::PythonConsole => Box::new(crate::ShowPythonConsole),
            Self::ClojureConsole => Box::new(crate::ShowClojureConsole),
            Self::AudioPlayer => Box::new(crate::ShowAudioPlayer),
            Self::SoundFontViewer => Box::new(crate::ShowSoundFontViewer),
            Self::Markers => Box::new(crate::ShowMarkers),
            Self::UndoHistory => Box::new(crate::ShowUndoHistory),
            Self::MidiInput => Box::new(crate::ShowMidiInput),
            Self::VirtualKeyboard => Box::new(crate::ShowVirtualKeyboard),
            Self::Properties => Box::new(crate::ShowProperties),
            Self::ScoreEditor => Box::new(crate::ShowScoreEditor),
            Self::Output => Box::new(crate::ShowOutput),
            Self::Mixer => Box::new(crate::ShowMixer),
            Self::Libraries => Box::new(crate::ShowLibraries),
            Self::ProjectSounds => Box::new(crate::ShowProjectSounds),
            Self::LibraryItem => Box::new(crate::ShowLibraryItem),
        }
    }
}

impl Workbench {
    pub(super) fn panes(&self) -> impl Iterator<Item = &Entity<Pane>> {
        self.groups.iter().flat_map(|(_, panes)| panes)
    }

    pub(super) fn pane_for(&self, key: PanelKey, cx: &App) -> Option<Entity<Pane>> {
        self.panes().find(|pane| pane.read(cx).key == key).cloned()
    }

    // Some project variants omit a view altogether. Their command path
    // stays on the caller's window. A missing native host vetoes the edit.
    pub(super) fn orchestra_editor(
        &self,
        p: &crate::project::ProjectEditor,
        cx: &App,
    ) -> Option<Entity<gpui_kit::component::input::EditorState>> {
        if p.instrument_tab() == crate::project::InstrumentTab::Udo {
            self.orchestra.as_ref()?.read(cx).opcodes.read(cx).editor()
        } else {
            p.instrument_editor(p.instrument_tab()).cloned()
        }
    }

    pub(super) fn in_view_window<R>(
        &self,
        key: PanelKey,
        window: &mut Window,
        cx: &mut App,
        action: impl FnOnce(&mut Window, &mut App) -> R,
    ) -> Option<R> {
        if let Some(panel) = self.pane_for(key, cx) {
            self.in_panel_window(panel.entity_id().into(), window, cx, action)
        } else {
            Some(action(window, cx))
        }
    }

    pub(super) fn performance_panel_visible(&self, id: PanelId, cx: &App) -> bool {
        let rails = self.rails.read(cx);
        let area = rails
            .host(id)
            .map_or_else(|| self.area.clone(), |(_, area)| area);
        rails.active(id).is_some() || super::score_panel::visible_tab(area.read(cx), id).is_some()
    }

    fn midi_presentation_changed(&self, cx: &mut App) {
        if let Some(midi) = &self.midi {
            let host = self.pane_for(PanelKey::MidiInput, cx).and_then(|pane| {
                let id = pane.entity_id().into();
                self.performance_panel_visible(id, cx)
                    .then(|| self.panel_window(id, cx))
            });
            midi.update(cx, |panel, cx| panel.presentation_changed(host, cx));
        }
    }

    pub(super) fn dock_changed(&mut self, cx: &mut Context<Self>) {
        self.invalidate_edge_drag(cx);
        self.frames.forget_reopened(self.area.read(cx));
        self.sync_drag_origins(cx);
        self.locations.remember(self.area.read(cx));
        self.retire_closed_libraries(cx);
        self.sync_media_tools(cx);
        self.midi_presentation_changed(cx);
        self.cancel_keyboard(cx);
        self.score_panel_layout_changed(cx);
        self.schedule_layout(cx);
    }

    pub(super) fn reset_locations(&mut self, cx: &mut App) {
        self.sync_drag_origins(cx);
        self.locations = PanelLocations::default();
        self.locations.remember(self.area.read(cx));
    }

    pub(super) fn window_commands(&self, mut el: Div, cx: &Context<Self>) -> Div {
        for pane in self.panes() {
            let key = pane.read(cx).key;
            let owner = cx.weak_entity();
            el = el.on_boxed_action(&*key.action(), move |_, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if Self::owns_window(window, cx) {
                        #[cfg(all(feature = "visual-audit", target_os = "macos"))]
                        if cx.has_global::<super::visual_audit::Audit>() {
                            cx.global_mut::<super::visual_audit::Audit>()
                                .routes
                                .push(key);
                        }
                        this.activate_panel(key, window, cx);
                    }
                });
            });
        }
        el
    }

    pub(super) fn activate_panel(
        &mut self,
        key: PanelKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_panel_with_file(key, None, window, cx);
    }

    pub(super) fn activate_panel_with_file(
        &mut self,
        key: PanelKey,
        file: Option<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tab) = self.pane_for(key, cx) else {
            return false;
        };
        if window.has_active_dialog(cx) {
            window.activate_window();
            return false;
        }
        // Revealing a sibling can detach Mixer before its input receives
        // Blur, including when a floating frame dispatches the command.
        if key != PanelKey::Mixer && !self.settle_mixer(None, window, cx) {
            return false;
        }
        if self.slideout(cx).is_some_and(|(_, _, _, pane)| pane != tab) {
            self.dismiss_slideout(window, cx);
            if self.slideout(cx).is_some() {
                return false;
            }
        }
        let id = tab.entity_id().into();
        self.preferences.focus_file = None;
        if self.queue_reveal(id, true) {
            self.preferences.focus_file = file;
            return true;
        }
        if self.reveal_floating_with_file(id, true, file.clone(), cx) {
            return true;
        }
        self.show_panel(id, window, cx);
        window.activate_window();
        self.focus_panel(id, window, cx);
        self.load_panel_file(id, file, window, cx);
        true
    }

    pub(super) fn focus_panel(&self, id: PanelId, window: &mut Window, cx: &mut App) {
        let Some(tab) = self.pane_by_id(id) else {
            return;
        };
        // An explicit Window command also reveals a manually scrolled-away
        // tab, even when both selection and keyboard focus stay the same.
        let key = tab.update(cx, |pane, cx| {
            pane.tab_reveal = pane.tab_reveal.wrapping_add(1);
            cx.notify();
            pane.key
        });
        // Programmatic reveals (including an engine diagnostic) retain their
        // caller's focus. A Window command explicitly transfers the keyboard.
        let focus = match (key, &self.playback) {
            (PanelKey::Score, _) => self.timeline.as_ref().map(|t| t.read(cx).surface_focus()),
            (PanelKey::ScoreEditor, Playback::Project(project)) => {
                let p = project.read(cx);
                if p.has_object_editor() {
                    None
                } else {
                    p.selected_phrase()
                        .and(p.draft.as_ref())
                        .map(|d| d.score.focus_handle(cx))
                }
            }
            (PanelKey::Libraries | PanelKey::ProjectSounds | PanelKey::LibraryItem, _) => self
                .library_panels()
                .map(|panels| panels.focus(key, window, cx)),
            (PanelKey::BlueLive, _) => self.blue_live.as_ref().map(|view| view.focus_handle(cx)),
            (
                PanelKey::JavaScriptConsole | PanelKey::PythonConsole | PanelKey::ClojureConsole,
                _,
            ) => self
                .consoles
                .iter()
                .find(|(k, view)| *k == key && view.read(cx).unavailable().is_none())
                .map(|(_, view)| view.focus_handle(cx)),
            (PanelKey::AudioPlayer | PanelKey::SoundFontViewer | PanelKey::FileManager, _) => self
                .media_tools
                .as_ref()
                .and_then(|tools| tools.focus(key, cx)),
            (PanelKey::VirtualKeyboard, _) => {
                self.keyboard.as_ref().map(|view| view.focus_handle(cx))
            }
            (PanelKey::Mixer, _) => self.mixer.as_ref().map(|view| view.focus_handle(cx)),
            (PanelKey::Orchestra, Playback::Project(project)) => {
                let p = project.read(cx);
                if let Some(editor) = self.orchestra_editor(p, cx) {
                    editor.update(cx, |editor, cx| editor.focus(window, cx));
                    return;
                }
                None
            }
            (
                PanelKey::Tables | PanelKey::GlobalOrchestra | PanelKey::GlobalScore,
                Playback::Project(project),
            ) => {
                if let Some(editor) = key
                    .project_code()
                    .and_then(|field| project.read(cx).project_code_editor(field))
                    .cloned()
                {
                    editor.update(cx, |editor, cx| editor.focus(window, cx));
                    return;
                }
                None
            }
            (PanelKey::Opcodes, _) => {
                let view = self.opcodes.as_ref();
                if let Some(editor) = view.and_then(|view| view.read(cx).editor()) {
                    editor.update(cx, |editor, cx| editor.focus(window, cx));
                    return;
                }
                view.map(|view| view.focus_handle(cx))
            }
            _ => None,
        }
        .unwrap_or_else(|| tab.focus_handle(cx));
        window.focus(&focus, cx);
    }

    pub(super) fn frames_changed(&mut self, cx: &mut Context<Self>) {
        self.midi_presentation_changed(cx);
        self.cancel_keyboard(cx);
        let mut hosts = std::collections::HashMap::new();
        for pane in self.panes() {
            let id = pane.entity_id().into();
            let host = self.frames.host(id);
            let floating = host.is_some();
            if let Some(host) = host {
                hosts.insert(id, host);
            }
            if pane.read(cx).floating != floating {
                pane.update(cx, |pane, cx| {
                    pane.floating = floating;
                    pane.drag_origin = None;
                    cx.notify();
                });
            }
        }
        self.rails.update(cx, |rails, cx| {
            rails.set_hosts(hosts);
            cx.notify();
        });
        self.dock_changed(cx);
        let main = self.main_window;
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            _ = main.update(cx, |_, window, cx| {
                _ = owner.update(cx, |this, cx| {
                    if Self::owns_window(window, cx) {
                        this.editors_host_changed(window, cx);
                    }
                });
            });
        });
        cx.notify();
    }

    // A child window may itself be dispatching the command. Defer until
    // both windows are available, then check that this is still its host.
    pub(super) fn reveal_floating(&self, id: PanelId, focus: bool, cx: &mut App) -> bool {
        self.reveal_floating_with_file(id, focus, None, cx)
    }

    fn reveal_floating_with_file(
        &self,
        id: PanelId,
        focus: bool,
        file: Option<std::path::PathBuf>,
        cx: &mut App,
    ) -> bool {
        let Some((handle, area)) = self.frames.host(id) else {
            return false;
        };
        let Some(pane) = self.pane_by_id(id) else {
            return false;
        };
        let owner = pane.read(cx).owner.clone();
        cx.defer(move |cx| {
            _ = handle.update(cx, |_, window, cx| {
                let Some(owner) = owner.upgrade() else { return };
                let shell = owner.read(cx);
                if !shell.frames.owns_content(window, cx)
                    || !shell
                        .frames
                        .host(id)
                        .is_some_and(|(h, a)| h == handle && a == area)
                {
                    return;
                }
                // Bringing a frame forward must leave its modal in control of
                // keyboard focus, especially Escape and editor shortcuts.
                if window.has_active_dialog(cx) {
                    if focus {
                        window.activate_window();
                    }
                    return;
                }
                area.update(cx, |area, cx| {
                    if let Some(zoomed) = area.zoomed_group()
                        && !super::locations::locate(area, id).is_some_and(|s| s.node == zoomed)
                    {
                        area.set_zoomed_out(window, cx);
                    }
                    area.select_panel(id, window, cx);
                });
                if focus {
                    window.activate_window();
                    owner.update(cx, |owner, cx| {
                        owner.focus_panel(id, window, cx);
                        owner.load_panel_file(id, file, window, cx);
                    });
                }
            });
        });
        true
    }
}
#[cfg(test)]
mod tests {
    use super::{PanelKey, Playback};
    use crate::{Input, project::ProjectEditor, test_support};
    use gpui_kit::{self as gpui, App, Focusable, TestAppContext, component::dock::PanelId};

    #[test]
    fn stable_panel_routes_and_shortcuts_are_unique() {
        let mut ids = std::collections::HashSet::new();
        let mut bindings = std::collections::HashSet::new();
        for key in PanelKey::ALL {
            assert!(ids.insert(key.name()));
            if let Some(binding) = key.shortcut() {
                assert!(bindings.insert(binding));
            }
        }
        assert!(!PanelKey::Source.closable());
    }

    #[gpui::test]
    fn opcode_workspace_requires_an_editable_project(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, false);
        view.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(!window.is_action_available(&crate::ShowOpcodes, cx));
            assert!(shell.read(cx).pane_for(PanelKey::Opcodes, cx).is_none());
        });
    }

    #[gpui::test]
    fn panel_keys_follow_the_focused_window_without_publishing_the_draft(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        let (other, mut other_view) =
            test_support::open(cx, Input::from(ProjectEditor::untitled()));
        let (editor, project, area, original) = view.update(|window, cx| {
            let workbench = shell.read(cx);
            let Playback::Project(p) = &workbench.playback else {
                unreachable!()
            };
            let editor = p.read(cx).draft.as_ref().unwrap().score.clone();
            let original = editor.read(cx).value();
            let p = p.clone();
            let area = workbench.area.clone();
            editor.update(cx, |e, cx| {
                e.set_value("i1 0 1 880", window, cx);
                e.focus(window, cx);
            });
            (editor, p, area, original)
        });
        view.run_until_parked();
        let tab_id =
            |key, cx: &App| PanelId::from(shell.read(cx).pane_for(key, cx).unwrap().entity_id());
        cx.read(|cx| {
            for key in [PanelKey::Orchestra, PanelKey::Opcodes, PanelKey::Properties] {
                assert!(area.read(cx).panel(tab_id(key, cx)).is_none());
            }
        });
        for key in [
            PanelKey::Output,
            PanelKey::Mixer,
            PanelKey::Orchestra,
            PanelKey::Orchestra,
            PanelKey::Opcodes,
            PanelKey::Opcodes,
            PanelKey::ProjectProperties,
            PanelKey::Properties,
            PanelKey::Score,
            PanelKey::ScoreEditor,
        ] {
            view.simulate_keystrokes(key.shortcut().unwrap());
            view.run_until_parked();
            view.update(|window, cx| {
                let id = tab_id(key, cx);
                let tree = area.read(cx).layout(key.placement()).unwrap();
                assert_eq!(tree.panels().filter(|p| *p == id).count(), 1, "{key:?}");
                let node = tree.find_panel_node(id).unwrap();
                let gpui::component::dock::PaneRef::Tabs { panels, active_ix } =
                    tree.find_node(node).unwrap().kind()
                else {
                    unreachable!()
                };
                assert_eq!(panels[active_ix], id, "{key:?}");
                assert!(window.is_action_available(&crate::CloseWindow, cx));
                assert!(project.read(cx).pending(cx));
                assert!(project.read(cx).history().unwrap().undo_label().is_none());
            });
        }
        view.update(|window, cx| {
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).value().as_ref(), "i1 0 1 880");
            assert_ne!(original, editor.read(cx).value());
        });
        other_view.run_until_parked();
        other_view.update(|_, cx| {
            let other = other.read(cx);
            for key in [PanelKey::Orchestra, PanelKey::Opcodes] {
                let tab = other.pane_for(key, cx).unwrap();
                assert!(other.area.read(cx).panel(tab.entity_id().into()).is_none());
            }
        });
    }
}

#[cfg(test)]
mod commands;
