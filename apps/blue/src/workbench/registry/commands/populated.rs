//! Exercise the populated panel comparison at the constrained audit size.
use super::{PanelKey, assert_revealed};
use crate::{style::probe::named_nodes, test_support, workbench::Playback, zoom};
use blue_data::project::ProjectCodeField;
use gpui_kit::{
    self as gpui, Focusable, Modifiers, Role, TestAppContext, VisualTestContext, px, size,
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

fn check(cx: &mut TestAppContext, group: &str) {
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
    for key in PanelKey::ALL.into_iter().filter(|k| {
        !matches!(
            k,
            PanelKey::Generated | PanelKey::Source | PanelKey::LibraryItem
        ) && k.menu_group() == group
    }) {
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
            });
            if let Some(key) = key.shortcut() {
                view.simulate_keystrokes(key);
            } else {
                view.update(|window, cx| window.dispatch_action(key.action(), cx));
            }
            assert_revealed(&shell, &pane, key, &mut view);
        }

        let (role, label, forward, reverse) = expected(key);
        let nodes = named_nodes(&mut view, role, label);
        assert_eq!(
            nodes.len(),
            if key == PanelKey::Markers { 2 } else { 1 },
            "{key:?}: {label}"
        );
        if key == PanelKey::UndoHistory {
            cx.read(|cx| {
                assert_eq!(
                    shell.read(cx).history_actions(Some(project.read(cx)), cx),
                    (false, false)
                )
            });
            for name in ["Undo", "Redo", "Stop playback", "All Notes Off", "Play"] {
                let buttons = named_nodes(&mut view, Role::Button, name);
                assert_eq!(buttons.len(), 1);
                let clickable = buttons[0]["on_action"]
                    .as_array()
                    .is_some_and(|actions| actions.iter().any(|a| a == "Click"));
                assert_eq!(clickable, name == "Play", "{name}: {:?}", buttons[0]);
            }
        }
        let focus = view.update(|window, cx| window.focused(cx).unwrap());
        for (binding, expected) in [("tab", forward), ("shift-tab", reverse)] {
            let before = view.update(|window, cx| window.focused(cx).unwrap());
            view.simulate_keystrokes(binding);
            view.run_until_parked();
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
    }
    if group == "Editors" {
        check_overflow(&mut view);
    }
}

fn check_overflow(view: &mut VisualTestContext) {
    // Clips was appended last. Selecting the first tab must bring it back
    // past the leading chevron, leaving the opposite edge scrollable.
    let first = "blue-tab-Score";
    let last = "blue-tab-Clips";
    let left = view.debug_bounds("dock-tabs-left").unwrap();
    assert!(view.debug_bounds(first).unwrap().right() < left.left());
    assert!(view.debug_bounds(last).unwrap().left() > left.right());
    view.simulate_keystrokes(PanelKey::Score.shortcut().unwrap());
    view.run_until_parked();
    // The strip adjusts its offset in prepaint and exposes the
    // newly visible tabs and chevrons on the following frame.
    let tabs = named_nodes(view, Role::Tab, "Score");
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
        Generated | Source | LibraryItem => unreachable!(),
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
