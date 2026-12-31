use super::*;
use crate::project::bsb::widget::Element;

fn tree(xml: &str) -> Widget {
    Widget::root(&Element::parse(xml).unwrap()).unwrap()
}

fn presets(xml: &str) -> Option<Preset> {
    Some(Preset::read(&Element::parse(xml).unwrap()).unwrap())
}

#[test]
fn slider_snaps_without_marking_selected_preset_on_noop() {
    let mut root = tree(
        r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="s">
            <objectName>amount</objectName>
            <automationAllowed>true</automationAllowed>
            <value>0.25</value><bdresolution>0.25</bdresolution>
        </bsbObject>
        </graphicInterface>"#,
    );
    let mut parameters = Vec::new();
    root.sync(&mut parameters, "owner");
    parameters[0].automation.points = vec![(0., 0.25), (1., 0.5)];
    let id = parameters[0].id.clone();
    let mut presets =
        presets(r#"<presetGroup currentPresetUniqueId="p"><preset uniqueId="p"/></presetGroup>"#);
    let set = |value| BsbEdit::SetValue {
        widget: "s".into(),
        value,
    };
    assert_eq!(
        root.edit_controls(&mut parameters, &mut presets, &[], &set(0.26)),
        Ok(false)
    );
    assert!(matches!(
        presets,
        Some(Preset::Group {
            modified: false,
            ..
        })
    ));
    assert_eq!(
        root.edit_controls(&mut parameters, &mut presets, &[], &set(1.01)),
        Err(EditError::InvalidBsbValue)
    );
    assert_eq!(
        root.edit_controls(&mut parameters, &mut presets, &[], &set(0.76)),
        Ok(true)
    );
    assert!(matches!(
        presets,
        Some(Preset::Group { modified: true, .. })
    ));
    assert_eq!(parameters[0].automation.fixed, 0.75);
    assert_eq!(parameters[0].automation.points, [(0., 0.25), (1., 0.5)]);
    assert_eq!(parameters[0].id, id);
}

#[test]
fn a_compound_axis_checks_only_changed_automation_members() {
    let mut root = tree(
        r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBXYController" uniqueId="xy" version="2">
            <objectName>pad</objectName>
            <automationAllowed>true</automationAllowed>
        </bsbObject>
        </graphicInterface>"#,
    );
    let mut parameters = Vec::new();
    root.sync(&mut parameters, "owner");
    parameters[1].automation.enabled = true;
    let edit = |x, y| BsbEdit::SetXy {
        widget: "xy".into(),
        x,
        y,
    };
    assert_eq!(
        root.edit_controls(&mut parameters, &mut None, &[], &edit(0.7, 0.5)),
        Ok(true)
    );
    assert_eq!(parameters[0].automation.fixed, 0.7);
    assert_eq!(parameters[1].automation.fixed, 0.5);
    assert_eq!(
        root.edit_controls(&mut parameters, &mut None, &[], &edit(0.7, 0.6)),
        Err(EditError::BsbAutomation)
    );
}

#[test]
fn preset_reads_legacy_knob_and_line_values_and_current_choice_identity() {
    let mut root = tree(
        r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="nested">
                <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="k" version="2">
                    <objectName>knob</objectName><minimum>10</minimum><maximum>30</maximum><value>15</value>
                </bsbObject>
                <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="d">
                    <objectName>choice</objectName>
                    <bsbDropdownItemList>
                        <bsbDropdownItem uniqueId="a"><value>A</value></bsbDropdownItem>
                        <bsbDropdownItem uniqueId="b"><value>B</value></bsbDropdownItem>
                    </bsbDropdownItemList>
                </bsbObject>
                <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject" uniqueId="l">
                    <objectName>envelope</objectName>
                    <lines><line varName="line" min="-2" max="2"/></lines>
                </bsbObject>
            </bsbObject>
        </bsbObject>
        </graphicInterface>"#,
    );
    let mut presets = presets(
        r#"<presetGroup><presetGroup name="legacy">
        <preset uniqueId="p">
            <setting name="knob">0.75</setting>
            <setting name="choice">id:b</setting>
            <setting name="envelope">line:0:0.25:1:0.75</setting>
            <setting name="removed-control">old text</setting>
        </preset></presetGroup></presetGroup>"#,
    );
    let edit = BsbEdit::Recall { preset: "p".into() };
    assert_eq!(
        root.edit_controls(&mut [], &mut presets, &[], &edit),
        Ok(true)
    );
    let mut rendered = "<knob> <choice> [<envelope_line>]".to_owned();
    root.substitute(&mut rendered, &[], 0, 0);
    assert_eq!(rendered, "25 B [0.0 -1 1 1]");
    assert_eq!(
        root.edit_controls(&mut [], &mut presets, &[], &edit),
        Ok(false)
    );
}

#[test]
fn refuses_compiled_and_parameter_binding_collisions() {
    let root = tree(
        r#"<graphicInterface>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBCheckBox">
                <objectName>toggle</objectName>
            </bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField">
                <objectName>toggle</objectName>
            </bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBValue">
                <objectName> gain </objectName>
            </bsbObject>
        </graphicInterface>"#,
    );
    let parameters = ["gain", " gain "].map(|name| {
        Parameter::from_control(name.into(), name.into(), 0., 1., 0., Resolution::default())
    });
    let bindings = Bindings::new(&root, &parameters);
    assert_eq!(
        bindings.resolve("toggle", "", true),
        Err(EditError::AmbiguousBsbBinding)
    );
    assert_eq!(
        bindings.resolve(" gain ", "", true),
        Err(EditError::AmbiguousBsbBinding)
    );
}
