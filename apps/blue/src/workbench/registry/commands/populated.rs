//! Exercise the populated panel comparison at the constrained audit size.
use super::{PanelKey, assert_revealed};
use crate::{style::probe::named_nodes, test_support, workbench::Playback, zoom};
use blue_data::project::ProjectCodeField;
use gpui_kit::{
    self as gpui, Action, Focusable, Keystroke, Modifiers, Role, TestAppContext, VisualTestContext,
    component::dock::PanelId, px, size,
};

fn study() -> String {
    let project = include_str!("../../../../../../rust/fixtures/exchange-study.blue");
    let udo = include_str!("../../../../../../rust/fixtures/project-udos.blue");
    let opcodes = &udo[udo.find("<opcodeList>").unwrap()..udo.find("<arrangement").unwrap()];
    let bin = include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/audio-bin.blue");
    let clips = bin[bin.find("<clips ").unwrap()..bin.find("</blueData>").unwrap()]
        .replace("launcher", "media-group")
        .replace("first", "media-track")
        .replace("take.wav", "source.wav");
    project.replace("</blueData>", &format!(r#"
    {opcodes}
    <tables>f 1 0 1024 10 1</tables>
    <globalOrcSco><globalOrc>giLevel init 0.25</globalOrc><globalSco>f 0 5</globalSco></globalOrcSco>
    <scratchPadData><scratchText>Pulse
Phrase</scratchText><isWordWrapEnabled>true</isWordWrapEnabled></scratchPadData>
    <markersList><marker name="A" time="1"/><marker name="B" time="3"/></markersList>
    <soundObjectLibrary><soundObject type="GenericScore" objRefId="bell">
        <name>Library Bell</name><subjectiveDuration>1</subjectiveDuration><score>i1 0 1 440 0.1</score>
    </soundObject></soundObjectLibrary>
    <liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="bell">
        <enabled>true</enabled><soundObject type="GenericScore"><name>Live Bell</name>
        <subjectiveDuration>1</subjectiveDuration><score>i1 0 1 550 0.1</score></soundObject>
    </liveObject></bin></liveObjectBins><tempo>95</tempo></liveData>
    {clips}
    </blueData>"#))
}

// Historical component IDs in GPUI Window order. Keep the expected bindings
// independent of PanelKey::shortcut(), which also installs the app keymap.
fn commands(group: &str) -> &'static [(&'static str, Option<&'static str>)] {
    match group {
        "Editors" => &[
            ("ScoreTopComponent", Some("cmd-1")),
            ("OrchestraTopComponent", Some("cmd-2")),
            ("UserDefinedOpcodeTopComponent", Some("cmd-3")),
            ("TablesTopComponent", Some("cmd-4")),
            ("GlobalOrchestraTopComponent", Some("cmd-5")),
            ("GlobalScoreTopComponent", Some("cmd-6")),
            ("ProjectPropertiesTopComponent", Some("cmd-7")),
            ("BlueLiveTopComponent", Some("cmd-8")),
            ("ClipsTopComponent", None),
        ],
        "Properties" => &[
            ("ScratchPadTopComponent", Some("f5")),
            ("SoundObjectPropertiesTopComponent", Some("f3")),
            ("LibrariesTopComponent", None),
            ("AudioFilePlayerTopComponent", Some("f6")),
            ("SoundFontViewerTopComponent", None),
            ("MarkersTopComponent", Some("shift-f4")),
            ("UndoHistoryTopComponent", None),
            ("MidiInputPanelTopComponent", None),
            ("SoundObjectLibraryTopComponent", Some("f4")),
        ],
        "Output" => &[
            ("ScoreObjectEditorTopComponent", Some("cmd-shift-e")),
            ("OutputTopComponent", Some("cmd-shift-o")),
            ("MixerTopComponent", Some("shift-f5")),
            ("VirtualKeyboardTopComponent", None),
            ("BlueFileManagerTopComponent", None),
        ],
        "REPL" => &[
            ("JavaScriptConsoleTopComponent", None),
            ("JythonConsoleTopComponent", None),
            ("ClojureConsoleTopComponent", None),
        ],
        _ => unreachable!(),
    }
}

fn check(cx: &mut TestAppContext, group: &'static str) {
    let (dir, shell, mut view) = test_support::open_score(cx, &study(), true);
    let project = view.update(|_, cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            panic!()
        };
        let project = project.clone();
        let files = owner.media_tools.as_ref().unwrap().files().clone();
        files.update(cx, |files, _| files.use_home(dir.path().to_owned()));
        project
    });
    view.simulate_accessibility_activation();
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    view.simulate_resize(size(px(900.), px(650.)));
    view.dispatch_action(zoom::ZoomIn);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert_eq!(cx.read(zoom::percent), 120);
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let assert_clean_history = |cx: &gpui::App, key: PanelKey| {
        assert!(matches!(
            &shell.read(cx).playback,
            Playback::Project(current) if current == &project
        ));
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.document().revision(), revision, "{key:?}");
        assert!(!history.dirty(), "dirty after changing {key:?}");
        assert_eq!(
            (history.undo_label(), history.redo_label()),
            (None, None),
            "{key:?}"
        );
    };
    let menus = crate::menus::application();
    let items = super::window_commands(&menus, group).collect::<Vec<_>>();
    let shared = commands(group);
    assert_eq!(items.len(), shared.len());
    for ((key, action), &(id, shortcut)) in items.into_iter().zip(shared) {
        assert_eq!(key.name(), id);
        let shortcut = shortcut.map(|binding| {
            if cfg!(target_os = "macos") {
                binding.to_owned()
            } else {
                binding.replace("cmd-", "ctrl-")
            }
        });
        assert_eq!(key.shortcut(), shortcut.as_deref(), "{id}");
        let pane = cx.read(|cx| shell.read(cx).pane_for(key, cx).unwrap());
        for text in [true, false] {
            if text {
                view.dispatch_action(crate::ShowGlobalOrchestra);
            } else {
                view.dispatch_action(crate::ShowScore);
            }
            view.run_until_parked();
            view.update(|window, cx| {
                let source = if text {
                    project
                        .read(cx)
                        .project_code_editor(ProjectCodeField::GlobalOrchestra)
                        .unwrap()
                        .focus_handle(cx)
                } else {
                    shell
                        .read(cx)
                        .timeline
                        .as_ref()
                        .unwrap()
                        .read(cx)
                        .surface_focus()
                };
                assert!(source.is_focused(window), "source {text} for {key:?}");
                assert!(
                    window.is_action_available(action, cx),
                    "disabled {id} from text={text}"
                );
                let bindings = window.bindings_for_action_in(action, &source);
                assert_eq!(
                    bindings.len(),
                    usize::from(shortcut.is_some()),
                    "{id} from text={text}"
                );
                if let Some(binding) = key.shortcut() {
                    let expected = Keystroke::parse(binding).unwrap();
                    let keys = bindings[0].keystrokes();
                    assert_eq!(keys.len(), 1, "{id}");
                    assert_eq!(keys[0].key(), expected.key, "{id}");
                    assert_eq!(keys[0].modifiers(), &expected.modifiers, "{id}");
                }
            });
            request_panel(cx, &mut view, key, action, &format!("from text={text}"));
            assert_revealed(&shell, &pane, key, &mut view);
            assert_selected_tab(&mut view, key, &format!("from text={text}"));
        }

        let (_, _, forward, reverse) = expected(key);
        assert_available_content(&mut view, key);
        if key == PanelKey::UndoHistory {
            cx.read(|cx| {
                assert_eq!(
                    shell.read(cx).history_actions(Some(project.read(cx)), cx),
                    (false, false)
                )
            });
            for name in ["Undo", "Redo", "Stop playback", "All Notes Off", "Play"] {
                assert_click(&mut view, name, name == "Play");
            }
        }
        let focus = view.update(|window, cx| window.focused(cx).unwrap());
        for (binding, expected) in [("tab", forward), ("shift-tab", reverse)] {
            let before = view.update(|window, cx| window.focused(cx).unwrap());
            view.simulate_keystrokes(binding);
            view.run_until_parked();
            check_focused_node(&mut view, key, binding);
            view.update(|window, cx| {
                assert!(
                    window.focused(cx).is_some(),
                    "{key:?} lost focus on {binding}"
                );
                // A pane-relative match alone would miss ignored keystrokes.
                // The three code editors retain focus through both keys.
                // Scratch Pad takes Tab into the pane and Shift-Tab stays
                // on that same child, not the command's initial handle.
                assert_eq!(
                    before.is_focused(window),
                    key.project_code().is_some()
                        || (key == PanelKey::ScratchPad && binding == "shift-tab"),
                    "{key:?} after {binding}"
                );
                let target = if focus.is_focused(window) {
                    Original
                } else if pane.focus_handle(cx).contains_focused(window, cx) {
                    Inside
                } else {
                    Outside
                };
                assert_eq!(target, expected, "{key:?} after {binding}");
            });
        }
        view.update(|window, cx| window.dispatch_action(key.action(), cx));
        assert_revealed(&shell, &pane, key, &mut view);

        let panel = PanelId::from(pane.entity_id());
        let area = cx.read(|cx| shell.read(cx).area.clone());
        // GPUI's debug selectors require static names, two per registered tab.
        let tab = view
            .debug_bounds(format!("blue-tab-{}", key.title()).leak())
            .unwrap();
        view.simulate_mouse_move(tab.center(), None, Modifiers::default());
        view.run_until_parked();
        let close = view
            .debug_bounds(format!("blue-close-tab-{}", key.title()).leak())
            .unwrap_or_else(|| panic!("missing close button for {key:?}"));
        view.simulate_click(close.center(), Modifiers::default());
        view.run_until_parked();
        cx.read(|cx| {
            assert!(area.read(cx).panel(panel).is_none(), "not closed {key:?}");
            assert!(
                !shell.read(cx).active_panel(panel, cx),
                "still active {key:?}"
            );
            assert_clean_history(cx, key);
        });
        assert!(
            named_nodes(&mut view, Role::Tab, key.title()).is_empty(),
            "closed tab {key:?}"
        );

        // Start the reopen command from a mounted editor after removing the
        // pane that held focus. Score itself needs a different editor.
        let source = if key == PanelKey::Score {
            PanelKey::GlobalOrchestra
        } else {
            PanelKey::Score
        };
        view.update(|window, cx| {
            shell.update(cx, |owner, cx| owner.activate_panel(source, window, cx))
        });
        let mounted = cx.read(|cx| shell.read(cx).pane_for(source, cx).unwrap());
        assert_revealed(&shell, &mounted, source, &mut view);
        view.update(|window, cx| {
            assert!(
                window.is_action_available(action, cx),
                "disabled after closing {key:?}"
            );
        });
        request_panel(cx, &mut view, key, action, "after close");
        assert_revealed(&shell, &pane, key, &mut view);
        assert_selected_tab(&mut view, key, "after reopen");
        assert_available_content(&mut view, key);
        cx.read(|cx| assert_clean_history(cx, key));
    }
    match group {
        "Editors" => check_overflow(
            &mut view,
            PanelKey::Score,
            "blue-tab-Score",
            "blue-tab-Clips",
        ),
        "Properties" => {
            check_overflow(
                &mut view,
                PanelKey::Properties,
                "blue-tab-Score Object Properties",
                "blue-tab-Project SoundObjects",
            );
            check_scratch_history(&mut view);
        }
        _ => {}
    }
}

fn request_panel(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    key: PanelKey,
    action: &dyn Action,
    context: &str,
) {
    if let Some(binding) = key.shortcut() {
        // Focus alone cannot tell if a repeat request was swallowed.
        let resolved = std::rc::Rc::new(std::cell::Cell::new(false));
        let observed = resolved.clone();
        let expected = action.boxed_clone();
        let _subscription = cx.update(|cx| {
            cx.observe_keystrokes(move |event, _, _| {
                observed.set(
                    event
                        .action
                        .as_deref()
                        .is_some_and(|a| a.partial_eq(&*expected)),
                );
            })
        });
        view.simulate_keystrokes(binding);
        assert!(resolved.get(), "unresolved {key:?} {context}");
    } else {
        view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
    }
}

fn assert_selected_tab(view: &mut VisualTestContext, key: PanelKey, context: &str) {
    let tabs = named_nodes(view, Role::Tab, key.title());
    assert_eq!(tabs.len(), 1, "{key:?} {context}");
    assert_eq!(tabs[0]["selected"], true, "{key:?} {context}");
}

fn assert_available_content(view: &mut VisualTestContext, key: PanelKey) {
    let (role, label, ..) = expected(key);
    let nodes = named_nodes(view, role, label);
    assert_eq!(
        nodes.len(),
        if key == PanelKey::Markers { 2 } else { 1 },
        "{key:?}: {label}"
    );
    match key {
        PanelKey::Tables => assert_eq!(nodes[0]["value"], "f 1 0 1024 10 1"),
        PanelKey::GlobalOrchestra => assert_eq!(nodes[0]["value"], "giLevel init 0.25"),
        PanelKey::GlobalScore => assert_eq!(nodes[0]["value"], "f 0 5"),
        PanelKey::ProjectProperties => assert_eq!(nodes[0]["value"], "Exchange study"),
        PanelKey::ScratchPad => assert_eq!(nodes[0]["value"], "Pulse\nPhrase"),
        PanelKey::Properties => assert_eq!(nodes[0]["value"], "4"),
        PanelKey::Mixer => assert_eq!(nodes[0]["value"], "0.00 dB"),
        PanelKey::AudioPlayer => {
            assert_click(view, "Enable Loop", false);
            assert_click(view, "Open", true);
        }
        _ => {}
    }
}

fn assert_click(view: &mut VisualTestContext, label: &str, enabled: bool) {
    let buttons = named_nodes(view, Role::Button, label);
    assert_eq!(buttons.len(), 1, "{label}");
    let clickable = buttons[0]["on_action"]
        .as_array()
        .is_some_and(|actions| actions.iter().any(|a| a == "Click"));
    assert_eq!(clickable, enabled, "{label}: {:?}", buttons[0]);
}

// The earlier traversal checks leave Scratch Pad unchanged. Use its actual
// Tab destination to edit, then exercise history through the visible buttons.
fn check_scratch_history(view: &mut VisualTestContext) {
    view.dispatch_action(crate::ShowScratchPad);
    view.run_until_parked();
    view.simulate_keystrokes("tab");
    view.run_until_parked();
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("Revised phrase");
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    for (undo, text) in [(true, "Pulse\nPhrase"), (false, "Revised phrase")] {
        view.dispatch_action(crate::ShowUndoHistory);
        view.run_until_parked();
        assert_click(
            view,
            if undo {
                "Undo Edit Scratch Pad"
            } else {
                "Redo Edit Scratch Pad"
            },
            true,
        );
        assert_click(view, if undo { "Redo" } else { "Undo" }, false);
        let button = if undo {
            "undo-history-undo"
        } else {
            "undo-history-redo"
        };
        let at = view.debug_bounds(button).unwrap().center();
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
        assert_eq!(view.debug_bounds("undo-history-current").is_some(), undo);
        view.dispatch_action(crate::ShowScratchPad);
        view.run_until_parked();
        let pad = named_nodes(view, Role::MultilineTextInput, "Scratch Pad");
        assert_eq!(pad[0]["value"], text);
    }
}

fn check_overflow(
    view: &mut VisualTestContext,
    key: PanelKey,
    first: &'static str,
    last: &'static str,
) {
    // Selecting the first tab brings it back past the leading chevron.
    let left = view.debug_bounds("dock-tabs-left").unwrap();
    assert!(view.debug_bounds(first).unwrap().right() < left.left());
    assert!(view.debug_bounds(last).unwrap().left() > left.right());
    view.simulate_keystrokes(key.shortcut().unwrap());
    view.run_until_parked();
    // The strip adjusts its offset in prepaint and exposes the
    // newly visible tabs and chevrons on the following frame.
    let tabs = named_nodes(view, Role::Tab, key.title());
    assert_eq!(tabs[0]["selected"], true);
    let right = view.debug_bounds("dock-tabs-right").unwrap();
    assert!(view.debug_bounds(last).unwrap().left() > right.right());
    assert!((view.debug_bounds(first).unwrap().left() - left.left()).abs() <= px(1.));
}

#[derive(Debug, PartialEq)]
enum Destination {
    Original,
    Inside,
    Outside,
}
use Destination::*;

// The first Tab is relative to the Window command's focus destination.
// Shift-Tab follows it. Pane roots need not themselves be tab stops.
fn expected(key: PanelKey) -> (Role, &'static str, Destination, Destination) {
    use PanelKey::*;
    use Role::{Button, Group, MultilineTextInput, Row, TextInput, TreeItem};
    match key {
        Score => (Button, "Mute layer Rhythm", Inside, Outside),
        Orchestra => (Row, "1, Pulse voice, Enabled", Inside, Outside),
        Opcodes => (
            Row,
            "AdjustLevel, MODERN, k, kLevel, kOffset",
            Inside,
            Original,
        ),
        Tables => (MultilineTextInput, "Tables editor", Original, Original),
        GlobalOrchestra => (
            MultilineTextInput,
            "Global Orchestra Csound editor",
            Original,
            Original,
        ),
        GlobalScore => (
            MultilineTextInput,
            "Global Score Csound editor",
            Original,
            Original,
        ),
        ProjectProperties => (MultilineTextInput, "Project title", Inside, Outside),
        BlueLive => (Button, "Live Bell", Inside, Original),
        Clips => (Button, "Launch Take in Hit", Inside, Outside),
        ScratchPad => (MultilineTextInput, "Scratch Pad", Inside, Inside),
        Properties => (TextInput, "Subjective Duration", Inside, Outside),
        Libraries => (Group, "Libraries need recovery", Inside, Outside),
        AudioPlayer => (Button, "Enable Loop", Outside, Inside),
        SoundFontViewer => (Button, "Choose SoundFont file", Inside, Outside),
        Markers => (Button, "Marker label", Inside, Outside),
        UndoHistory => (Button, "Undo", Outside, Outside),
        MidiInput => (Button, "Key Mapping", Inside, Outside),
        ProjectSounds => (TreeItem, "Library Bell", Outside, Original),
        ScoreEditor => (Button, "Select Click", Inside, Outside),
        Output => (Role::Log, "Engine output", Outside, Outside),
        Mixer => (Role::Slider, "Gain for Master", Inside, Outside),
        VirtualKeyboard => (Group, "Virtual Keyboard piano", Outside, Original),
        FileManager => (TreeItem, "Home", Inside, Outside),
        JavaScriptConsole => (
            MultilineTextInput,
            "JavaScript Console command",
            Outside,
            Original,
        ),
        PythonConsole => (
            MultilineTextInput,
            "Python Console command",
            Outside,
            Original,
        ),
        ClojureConsole => (
            MultilineTextInput,
            "Clojure REPL command",
            Outside,
            Original,
        ),
        Source | LibraryItem => unreachable!(),
    }
}
#[gpui::test]
fn editors(cx: &mut TestAppContext) {
    check(cx, "Editors");
}
#[gpui::test]
fn properties(cx: &mut TestAppContext) {
    check(cx, "Properties");
}
#[gpui::test]
fn output(cx: &mut TestAppContext) {
    check(cx, "Output");
}
#[gpui::test]
fn repl(cx: &mut TestAppContext) {
    check(cx, "REPL");
}

#[gpui::test]
fn populated_shortcuts_keep_editor_values_and_canvas_traversal_across_zoom(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = test_support::open_score(cx, &study(), true);
    view.simulate_accessibility_activation();
    view.simulate_resize(size(px(900.), px(650.)));
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let pane = |key| cx.read(|cx| shell.read(cx).pane_for(key, cx).unwrap());
    let score = pane(PanelKey::Score);
    let code = pane(PanelKey::GlobalScore);
    view.simulate_keystrokes(&format!("{modifier}-6"));
    assert_revealed(&shell, &code, PanelKey::GlobalScore, &mut view);
    for (steps, level) in [(-5_i32, 50), (15, 200), (10, 300), (0, 100)] {
        let key = match steps.signum() {
            -1 => "-",
            1 => "+",
            _ => "0",
        };
        for _ in 0..steps.unsigned_abs().max(1) {
            view.simulate_keystrokes(&format!("{modifier}-{key}"));
        }
        view.run_until_parked();
        assert_eq!(view.read(zoom::percent), level);
        check_focused_node(&mut view, PanelKey::GlobalScore, "zoom");

        view.simulate_keystrokes(&format!("{modifier}-1"));
        assert_revealed(&shell, &score, PanelKey::Score, &mut view);
        for key in ["tab", "shift-tab"] {
            view.simulate_keystrokes(key);
            view.run_until_parked();
            check_focused_node(&mut view, PanelKey::Score, key);
        }
        // Re-enter the actual canvas before using its editor shortcut.
        view.simulate_keystrokes(&format!("{modifier}-1"));
        assert_revealed(&shell, &score, PanelKey::Score, &mut view);
        view.update(|window, cx| {
            let timeline = shell.read(cx).timeline.as_ref().unwrap();
            assert!(timeline.read(cx).surface_focus().is_focused(window));
        });
        view.simulate_keystrokes(&format!("{modifier}-6"));
        assert_revealed(&shell, &code, PanelKey::GlobalScore, &mut view);
        check_focused_node(&mut view, PanelKey::GlobalScore, "shortcut");
        let editors = named_nodes(
            &mut view,
            Role::MultilineTextInput,
            "Global Score Csound editor",
        );
        assert_eq!(editors.len(), 1);
        assert_eq!(editors[0]["value"], "f 0 5");
        let tabs = named_nodes(&mut view, Role::Tab, PanelKey::GlobalScore.title());
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0]["selected"], true);
    }
}

// Check the focused node itself. Merely finding these names anywhere in the
// current window would also match unfocused controls and background docks.
fn check_focused_node(view: &mut VisualTestContext, key: PanelKey, binding: &str) {
    use PanelKey::*;
    use Role::{Button, Tab, TextInput};
    let (role, label) = match (key, binding) {
        (Tables | GlobalOrchestra | GlobalScore | ScratchPad, _)
        | (JavaScriptConsole | PythonConsole | ClojureConsole | VirtualKeyboard, "shift-tab") => {
            let (role, label, ..) = expected(key);
            (role, label)
        }
        (Score, "tab") => (Button, "Score"),
        (Orchestra, "tab") => (Button, "Add an instrument"),
        (Opcodes, "tab") => (Role::Splitter, "Resize UDO list and definition"),
        (ProjectProperties, "tab") => (Button, "Project Information"),
        (BlueLive, "tab") => (Button, "Live Space"),
        (Properties, "tab") => (TextInput, "Name"),
        (Libraries, "tab") => (Button, "Retry"),
        // Leaving the last stop in the inspector wraps to the first window
        // button. Only macOS puts the menu outside the Workbench.
        (AudioPlayer | ProjectSounds | UndoHistory, "tab") => {
            if cfg!(target_os = "macos") {
                (Button, "Previous marker")
            } else {
                (Button, "File")
            }
        }
        (SoundFontViewer, "tab") => (Button, "Choose SoundFont file"),
        (Markers, "tab") => (Button, "Marker time base"),
        (MidiInput, "tab") => (Button, "Key Mapping"),
        (ScoreEditor, "tab") => (TextInput, "Beats"),
        (Mixer, "tab") => (Role::CheckBox, "Enabled"),
        (FileManager, "tab") => (Button, "Refresh roots"),
        (Output | VirtualKeyboard | JavaScriptConsole | PythonConsole | ClojureConsole, "tab") => {
            (Tab, "Score Object Properties")
        }
        (Opcodes, "shift-tab") => (Role::Table, "Project UDOs"),
        (AudioPlayer, "shift-tab") => (Button, "Open"),
        (ProjectSounds, "shift-tab") => (Role::Tree, "Project SoundObjects"),
        (Clips, "tab") => (Role::Group, "Clips"),
        (BlueLive, "shift-tab") => (Role::Group, "Blue Live"),
        (_, "shift-tab") => (Tab, key.title()),
        _ => unreachable!(),
    };
    let tree: serde_json::Value = view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
    });
    let id = tree["gpui_focus"]
        .as_str()
        .unwrap_or_else(|| panic!("no focused node for {key:?} after {binding}"));
    let aria = &tree["nodes"][id]["aria"];
    assert_eq!(aria["role"], format!("{role:?}"), "{key:?} after {binding}");
    assert_eq!(aria["label"], label, "{key:?} after {binding}");
}
