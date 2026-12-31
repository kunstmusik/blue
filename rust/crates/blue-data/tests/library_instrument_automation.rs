//! Automated BlueSynthBuilder parameters keep their curves through the library.
use blue_data::project::{
    ArrangementEdit, AutomationParameter, InstrumentClipboard, ProjectDocument, ProjectOperation,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

/// An enabled curve and a disabled curve that still holds points.
const VOICE: &str = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Swept</name>
  <instrumentText>kGain = &lt;gain&gt;
kPan = &lt;pan&gt;
aTone poscil kGain, 440
outs aTone * kPan, aTone</instrumentText>
  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-knob">
      <objectName>gain</objectName><value>0.5</value><automationAllowed>true</automationAllowed></bsbObject>
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="pan-knob">
      <objectName>pan</objectName><value>0.25</value><automationAllowed>true</automationAllowed></bsbObject>
  </bsbObject></graphicInterface>
  <parameterList>
    <parameter name="gain" uniqueId="gain-id" min="0" max="1" value="0.5" bdresolution="-1" automationEnabled="true">
      <line version="2" min="0" max="1" bdresolution="-1" color="-65536"><linePoint x="0" y="0.1"/><linePoint x="1" y="0.9"/><linePoint x="4" y="0.2"/></line></parameter>
    <parameter name="pan" uniqueId="pan-id" min="0" max="1" value="0.25" bdresolution="0.05" curve="EXPONENTIAL" automationEnabled="false">
      <line version="2" min="0" max="1" bdresolution="0.05"><linePoint x="0" y="0.75"/><linePoint x="3" y="0.25"/></line></parameter>
  </parameterList></instrument>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "automation.blue", "automation");
    assert!(report.ok, "{:?}", report.diagnostics);
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

/// The sine project with the automated voice authored in place.
fn authored() -> String {
    SINE.replace(
        "</arrangement>",
        &format!(
            "<instrumentAssignment arrangementId=\"2\">{VOICE}</instrumentAssignment></arrangement>"
        ),
    )
}

fn parameters(document: &ProjectDocument, voice: usize) -> Vec<AutomationParameter> {
    let owner = document.instrument_targets()[voice].id.clone();
    document
        .automation_snapshot()
        .parameters
        .into_iter()
        .filter(|parameter| parameter.owner == owner)
        .collect()
}

fn assert_same_curves(left: &[AutomationParameter], right: &[AutomationParameter]) {
    assert_eq!((left.len(), right.len()), (2, 2));
    for (left, right) in left.iter().zip(right) {
        assert_eq!(
            (&left.name, left.enabled, &left.points, &left.curve),
            (&right.name, right.enabled, &right.points, &right.curve)
        );
        assert_eq!(
            (left.fixed, &left.resolution, left.color),
            (right.fixed, &right.resolution, right.color)
        );
        // The layer automation menu offers the inserted parameters.
        assert!(left.menu && left.eligible && right.menu && right.eligible);
    }
}

fn paste(document: &mut ProjectDocument, clipboard: &InstrumentClipboard) {
    let after = document.instrument_targets().last().unwrap().id.clone();
    let patch = document.arrangement_patch(ArrangementEdit::Paste {
        insert_after: Some(after),
        clipboard: clipboard.clone(),
    });
    let before = save(document);
    let change = document
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    let after = save(document);
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(save(document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(document), after);
}

/// Library storage is XML, so read the copy back as a library item would be.
fn stored(document: &ProjectDocument, voice: usize) -> InstrumentClipboard {
    let target = document.instrument_targets()[voice].id.clone();
    let copied = document.copy_library_instrument(&target).unwrap();
    InstrumentClipboard::from_library_xml(copied.xml()).unwrap()
}

#[test]
fn automation_survives_the_library_into_another_project_and_back() {
    let source = load(&authored());
    let library = stored(&source, 1);
    let detached = library.xml().to_owned();

    let mut other = load(SINE);
    paste(&mut other, &library);
    assert_same_curves(&parameters(&source, 1), &parameters(&other, 1));
    assert_eq!(other.to_csd().unwrap(), source.to_csd().unwrap());
    assert_eq!(other.to_disk_csd().unwrap(), source.to_disk_csd().unwrap());
    assert!(other.to_disk_csd().unwrap().contains("gk_blue_auto0"));
    let reopened = load(&save(&other));
    assert_same_curves(&parameters(&source, 1), &parameters(&reopened, 1));
    assert_eq!(
        reopened.to_disk_csd().unwrap(),
        source.to_disk_csd().unwrap()
    );

    // Back into the source project: a second copy with its own identities.
    let mut back = load(&authored());
    paste(&mut back, &stored(&other, 1));
    let (original, copy) = (parameters(&back, 1), parameters(&back, 2));
    assert_same_curves(&original, &copy);
    for (original, copy) in original.iter().zip(&copy) {
        assert_ne!(original.id, copy.id);
    }
    assert_eq!(save(&load(&save(&back))), save(&back));
    assert_eq!(library.xml(), detached);
}

#[test]
fn inserted_curves_are_independent_of_the_library_copy() {
    use blue_data::project::AutomationEdit;
    let source = load(&authored());
    let library = stored(&source, 1);
    let detached = library.xml().to_owned();
    let mut document = load(&authored());
    paste(&mut document, &library);
    let original = parameters(&document, 1);
    let inserted = parameters(&document, 2);
    let layer = document.automation_snapshot().layers[0].id.clone();
    let (owner, id) = (inserted[0].owner.clone(), inserted[0].id.clone());
    for edit in [
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
        AutomationEdit::MovePoint {
            owner,
            id,
            index: 1,
            time: 2.,
            value: 0.3,
        },
    ] {
        let patch = document.automation_patch(layer.clone(), edit);
        document
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
    }
    assert_eq!(parameters(&document, 2)[0].points[1], (2., 0.3));
    assert_eq!(parameters(&document, 1), original);
    assert_eq!(library.xml(), detached);
}

#[test]
fn detached_bsb_edits_fixed_pan_without_quantizing_it_or_changing_curves() {
    use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
    let source = ResourceSource {
        kind: ResourceKind::Instrument,
        origin: ResourceOrigin::Library,
        label: "Swept".into(),
        id_prefix: "swept".into(),
    };
    let read = |xml| read_resource_xml(xml, &source).value.unwrap();
    let original = read(VOICE);
    let before = original.edited_xml(&[]).unwrap();
    assert!(original.bsb_knob_edit("gain-knob", 0.9).is_err());
    let edit = original.bsb_knob_edit("pan-knob", 0.37).unwrap();
    let result = original.edited_xml_with_bsb(&[], &[], &[edit]).unwrap();
    let expected = VOICE
        .replace("<value>0.25</value>", "<value>0.37</value>")
        .replace(r#"value="0.25""#, r#"value="0.37""#);
    assert_eq!(result, read(&expected).edited_xml(&[]).unwrap());
    assert_eq!(read(&result).edited_xml(&[]).unwrap(), result);
    assert!(result.contains(r#"bdresolution="0.05""#));
    assert_eq!(original.edited_xml(&[]).unwrap(), before);
}
