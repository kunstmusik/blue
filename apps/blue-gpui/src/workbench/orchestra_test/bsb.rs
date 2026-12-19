use super::{VOICES, click, show, tabs::edit_page};
use crate::project::{InstrumentTab, ProjectEditor};
use crate::workbench::Playback;
use blue_data::project::{ArrangementEdit, BsbEdit, ProjectOperation};
use gpui_kit::{self as gpui, TestAppContext};

const BUILDER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../rust/crates/blue-data/tests/bsb-controls.blue"
));
const UDO: &str = r#"<opcodeList>
    <udo><opcodeName>DraftTestGain</opcodeName><outTypes>i</outTypes><inTypes>i</inTypes>
    <codeBody>iGain xin
  xout iGain</codeBody><comments>Embedded UDO</comments></udo>
  </opcodeList></instrument>"#;
const BODY: &str = "iGain DraftTestGain 0.16\naTone poscil iGain * <gain>, 330\nouts aTone, aTone";
const ALWAYS_ON: &str = "kBuilder init 0";
const GLOBAL_ORC: &str = "giBuilderLevel init 0.125";
const GLOBAL_SCO: &str = "; builder score";
const COMMENTS: &str = "Change gain & frequency\n\t<notes>";

#[gpui::test]
fn builder_draft_switches_applies_and_restores_all_fields(cx: &mut TestAppContext) {
    let xml = BUILDER
        .replace("</instrument>", UDO)
        .replace("</arrangement>", VOICES);
    let (dir, shell, mut view) = crate::test_support::open_score(cx, &xml, true);
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("fixture must open in a project workbench");
        };
        project.clone()
    });
    let (original, interface) = cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instrument_tab(), InstrumentTab::Interface);
        assert_eq!(project.instruments()[0].always_on.as_deref(), Some(""));
        let original = project.instruments().to_vec();
        let document = project.history().unwrap().document();
        assert!(
            original[0]
                .udo_code
                .as_ref()
                .unwrap()
                .contains("DraftTestGain")
        );
        let interface = document.bsb_interface(&original[0].id).unwrap();
        (original, interface)
    });
    assert!(view.debug_bounds("instrument-body").is_none());

    click(&mut view, "orchestra-tab-code");
    let editor = view.debug_bounds("instrument-body").unwrap();
    let code_tab = view.debug_bounds("orchestra-tab-body").unwrap();
    assert!(code_tab.top() >= editor.bottom());
    edit_page(&mut view, &project, InstrumentTab::Body, BODY);
    click(&mut view, "orchestra-tab-always-on");
    edit_page(&mut view, &project, InstrumentTab::AlwaysOn, ALWAYS_ON);
    click(&mut view, "orchestra-tab-global-orc");
    edit_page(&mut view, &project, InstrumentTab::GlobalOrc, GLOBAL_ORC);
    click(&mut view, "orchestra-tab-global-sco");
    edit_page(&mut view, &project, InstrumentTab::GlobalSco, GLOBAL_SCO);
    click(&mut view, "orchestra-tab-udo");
    assert!(view.debug_bounds("instrument-udo").is_some());
    assert!(cx.read(|cx| {
        project
            .read(cx)
            .instrument_editor(InstrumentTab::Udo)
            .is_none()
    }));
    click(&mut view, "orchestra-tab-comments");
    edit_page(&mut view, &project, InstrumentTab::Comments, COMMENTS);
    click(&mut view, "orchestra-tab-editor");
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::Udo
    );
    click(&mut view, "orchestra-tab-code");
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::GlobalSco
    );

    click(&mut view, "orchestra-tab-interface");
    view.update(|_, cx| {
        let project = project.read(cx);
        let document = project.history().unwrap().document();
        let op = ProjectOperation::Arrangement(document.arrangement_patch(ArrangementEdit::Bsb {
            target: original[0].id.clone(),
            edit: BsbEdit::SetValue {
                widget: "gain-control".into(),
                value: 0.75,
            },
        }));
        let orchestra = shell.read(cx).orchestra.as_ref().unwrap().clone();
        orchestra.update(cx, |_, cx| cx.emit(op));
    });
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("pending project edits")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        let history = project.history().unwrap();
        assert!(!history.dirty());
        assert_eq!(
            history.document().bsb_interface(&original[0].id).unwrap(),
            interface
        );
    });

    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::Interface
    );
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Apply");
    view.run_until_parked();
    let edited = cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        let edited = project.instruments().to_vec();
        assert_eq!(project.instrument_tab(), InstrumentTab::Body);
        assert_eq!(project.selected_instrument(), Some(original[1].id.as_str()));
        assert!(project.instrument_editor(InstrumentTab::AlwaysOn).is_none());
        assert!(!project.pending(cx));
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Edit BlueSynthBuilder fields"));
        assert_eq!(edited[0].id, original[0].id);
        assert_eq!(edited[0].text.as_deref(), Some(BODY));
        assert_eq!(edited[0].always_on.as_deref(), Some(ALWAYS_ON));
        assert_eq!(edited[0].global_orc.as_deref(), Some(GLOBAL_ORC));
        assert_eq!(edited[0].global_sco.as_deref(), Some(GLOBAL_SCO));
        assert_eq!(edited[0].comment.as_deref(), Some(COMMENTS));
        assert_eq!(edited[0].udo_code, original[0].udo_code);
        assert_eq!(&edited[1..], &original[1..]);
        assert_eq!(
            history.document().bsb_interface(&original[0].id).unwrap(),
            interface
        );
        assert!(project.csd().unwrap().contains(ALWAYS_ON));
        edited
    });
    click(&mut view, "instrument-0");
    assert_eq!(
        cx.read(|cx| project.read(cx).instrument_tab()),
        InstrumentTab::Interface
    );
    click(&mut view, "orchestra-tab-code");
    click(&mut view, "orchestra-tab-always-on");
    edit_page(
        &mut view,
        &project,
        InstrumentTab::AlwaysOn,
        "kDiscard init 1",
    );
    click(&mut view, "orchestra-tab-interface");
    click(&mut view, "instrument-1");
    cx.simulate_prompt_answer("Discard");
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.selected_instrument(), Some(original[1].id.as_str()));
        assert_eq!(project.instruments(), edited);
        assert!(!project.pending(cx));
    });

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let saved = cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert!(!history.dirty());
        history.document().project().unwrap().save_xml()
    });
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml(),
        saved
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments(), original);
        assert!(project.history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert_eq!(project.instruments(), edited);
        assert_eq!(
            history.document().bsb_interface(&original[0].id).unwrap(),
            interface
        );
        assert!(!history.dirty());
    });
}
