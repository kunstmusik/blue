use super::{Element, MAX_EXPANDED_KEY_BYTES, Widget, Writer};
use crate::project::mixer::{Parameter, Resolution};

#[test]
fn bank_bindings_keep_historical_duplicates_and_trim_like_electron() {
    let xml = r#"<graphicInterface>
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank">
        <objectName>b&#xfeff;</objectName><automationAllowed>false</automationAllowed>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"/>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>0.4</value></bsbObject>
    </bsbObject></graphicInterface>"#;
    let mut tree = Widget::root(&Element::parse(xml).unwrap()).unwrap();
    let mut first = Parameter::from_control(
        "first".into(),
        "b_0".into(),
        0.,
        1.,
        0.5,
        Resolution::default(),
    );
    let mut last = first.clone();
    last.id = "last".into();
    first.automation.enabled = true;
    let mut params = vec![first, last];
    tree.sync(&mut params, "i");
    assert_eq!(params.len(), 2);
    params[1].automation.enabled = true;
    tree.sync(&mut params, "i");
    assert_eq!(params.len(), 3);
    assert_eq!(params[2].name, "b_1");
    assert_eq!(params[2].automation.fixed, 0.4);
    let mut normal = Widget::root(&Element::parse(&xml.replace("&#xfeff;", "")).unwrap()).unwrap();
    normal.sync(&mut params, "i");
    let mut text = "<b_0> <b_1>".to_owned();
    normal.substitute(&mut text, &params, 0, 0);
    assert_eq!(text, "gk_blue_auto0 gk_blue_auto2");
}

fn write(widget: &Widget) -> String {
    let mut writer = Writer::default();
    writer.open("graphicInterface", &[]);
    widget.write(&mut writer);
    writer.close("graphicInterface");
    writer.finish()
}

#[test]
fn bank_allocates_default_member_without_stealing_later_ids() {
    let xml = r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSliderBank" id="bank">
            <objectName>levels</objectName><minimum>0.5</minimum>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSlider" uniqueId="bsb-0">
            <objectName>sibling</objectName>
        </bsbObject>
    </graphicInterface>"#;
    let tree = Widget::root(&Element::parse(xml).unwrap()).unwrap();
    let mut text = "<levels_0> <levels_1> <sibling>".to_owned();
    tree.substitute(&mut text, &[], 0, 0);
    assert_eq!(text, "0.5 <levels_1> 0");

    let canonical = write(&tree);
    assert!(canonical.contains(r#"BSBVSliderBank" uniqueId="bank">"#));
    assert!(canonical.contains(r#"BSBVSlider" version="2" uniqueId="bsb-1">"#));
    assert_eq!(
        canonical,
        write(&Widget::root(&Element::parse(&canonical).unwrap()).unwrap())
    );
}

#[test]
fn enabled_y_parameter_restores_automation_and_creates_x() {
    let xml = r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBXYController" uniqueId="pad">
            <objectName>pad</objectName><xMin>10</xMin><xMax>20</xMax><xValue>0.25</xValue>
        </bsbObject>
    </graphicInterface>"#;
    let mut tree = Widget::root(&Element::parse(xml).unwrap()).unwrap();
    let mut p = Parameter::from_control(
        "authored".into(),
        "padY".into(),
        0.,
        1.,
        0.875,
        Resolution::default(),
    );
    p.automation.enabled = true;
    let mut parameters = vec![p];
    tree.sync(&mut parameters, "instrument");
    assert_eq!(parameters.len(), 2);
    assert_eq!(parameters[0].id, "authored");
    assert_eq!(parameters[0].automation.fixed, 0.875);
    assert_eq!(parameters[1].name, "padX");
    assert_eq!(parameters[1].automation.fixed, 12.5);

    let mut text = "<padX> <padY>".to_owned();
    tree.substitute(&mut text, &parameters, 3, 0);
    assert_eq!(text, "gk_blue_auto4 gk_blue_auto3");

    let canonical = write(&tree);
    assert!(canonical.contains("<automationAllowed>true</automationAllowed>"));
    assert!(canonical.contains("<yValue>0.5</yValue>"));
}

#[test]
fn rejects_unstable_bank_quantization_before_publication() {
    let input = Element::parse(
        r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank">
            <maximum>1.08</maximum><bdresolution>0.1</bdresolution>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>1.06</value></bsbObject>
        </bsbObject></graphicInterface>"#,
    )
    .unwrap();
    let issue = Widget::root(&input).unwrap_err();
    assert_eq!(issue.code, "value");
    assert_eq!(issue.member.as_deref(), Some("value"));
    assert_eq!(issue.value.as_deref(), Some("1.06"));
}

#[test]
fn bank_rejects_a_step_that_exceeds_the_exact_intermediate() {
    let root=Element::parse(r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank"><maximum>1e45</maximum><bdresolution>10000000000000000000000000000e15</bdresolution><bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>1.4e43</value></bsbObject></bsbObject></graphicInterface>"#).unwrap();
    assert!(
        Widget::root(&root)
            .unwrap_err()
            .message
            .contains("outside quantization range")
    );
}

#[test]
fn expanded_bank_key_budget_applies_across_the_interface() {
    let long_name = "a".repeat(MAX_EXPANDED_KEY_BYTES / 48);
    let sliders = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"/>"#.repeat(24);
    let bank = format!(
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank">
            <objectName>{long_name}</objectName><automationAllowed>true</automationAllowed>
            {sliders}
        </bsbObject>"#,
    );
    for (banks, accepted) in [(bank.clone(), true), (bank.repeat(2), false)] {
        let input =
            Element::parse(&format!("<graphicInterface>{banks}</graphicInterface>")).unwrap();
        let result = Widget::root(&input);
        if accepted {
            assert!(result.is_ok());
        } else {
            let issue = result.unwrap_err();
            assert_eq!(issue.member.as_deref(), Some("objectName"));
            assert_eq!(
                issue.message,
                "Expanded widget keys exceed the graphic interface size limit.",
            );
        }
    }
}

#[test]
fn replacement_keys_cover_every_widget_kind_and_match_substitution() {
    use super::BsbReplacementKey;
    let xml = r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob">
            <objectName>kFreq</objectName><value>0.5</value>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider">
            <objectName>hGain</objectName><value>0.2</value>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSlider">
            <objectName>vPan</objectName><value>0.5</value>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank">
            <objectName>hBank</objectName>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>0.1</value></bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>0.2</value></bsbObject>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSliderBank">
            <objectName>vBank</objectName>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSlider"><value>0.3</value></bsbObject>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBXYController">
            <objectName>xy</objectName>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBCheckBox">
            <objectName>chk</objectName><selected>true</selected>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" version="2">
            <objectName>dd</objectName>
            <bsbDropdownItemList>
                <bsbDropdownItem><name>A</name><value>1</value></bsbDropdownItem>
            </bsbDropdownItemList>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField">
            <objectName>txt</objectName><value>hello</value>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBValue">
            <objectName>val</objectName><defaultValue>2</defaultValue>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLineObject">
            <objectName>env</objectName>
            <lines>
                <line name="a" min="0" max="1" color="-1" rightBound="false" endPointsLinked="false">
                    <linePoint x="0" y="0"/><linePoint x="1" y="1"/>
                </line>
                <line name="b" min="0" max="1" color="-1" rightBound="false" endPointsLinked="false">
                    <linePoint x="0" y="0.5"/><linePoint x="1" y="0.5"/>
                </line>
            </lines>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector">
            <objectName>filePath</objectName><fileName>a.wav</fileName><stringChannelEnabled>false</stringChannelEnabled>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBFileSelector">
            <objectName>fileChan</objectName><fileName>b.wav</fileName><stringChannelEnabled>true</stringChannelEnabled>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown">
            <objectName>sub</objectName><channelOutput>Master</channelOutput>
        </bsbObject>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob">
                <objectName>nested-knob</objectName><value>0.25</value>
            </bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel">
                <objectName>ignoredLabel</objectName><label>Title</label>
            </bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob">
                <objectName></objectName><value>0.5</value>
            </bsbObject>
        </bsbObject>
        </bsbObject>
    </graphicInterface>"#;
    let tree = Widget::root(&Element::parse(xml).unwrap()).unwrap();
    let expected = [
        ("kFreq", "Knob"),
        ("hGain", "HSlider"),
        ("vPan", "VSlider"),
        ("hBank_0", "HSliderBank"),
        ("hBank_1", "HSliderBank"),
        ("vBank_0", "VSliderBank"),
        ("xyX", "XYController"),
        ("xyY", "XYController"),
        ("chk", "CheckBox"),
        ("dd", "Dropdown"),
        ("txt", "TextField"),
        ("val", "ValueDisplay"),
        ("env_a", "LineObject"),
        ("env_b", "LineObject"),
        ("filePath", "FileSelector"),
        ("fileChan", "FileSelector"),
        ("sub", "SubChannelDropdown"),
        ("nested-knob", "Knob"),
    ]
    .into_iter()
    .map(|(key, widget_kind)| BsbReplacementKey {
        key: key.to_owned(),
        widget_kind,
    })
    .collect::<Vec<_>>();
    let keys = tree.replacement_keys();
    assert_eq!(keys, expected);

    let replacements = tree.control_replacements(&[], 0, 0);
    let substituted_keys: Vec<_> = replacements.iter().map(|(k, _)| k.as_str()).collect();
    let key_names: Vec<_> = keys.iter().map(|k| k.key.as_str()).collect();
    assert_eq!(key_names, substituted_keys);

    let mut template = keys
        .iter()
        .map(|k| format!("<{}>", k.key))
        .collect::<Vec<_>>()
        .join(" ");
    tree.substitute(&mut template, &[], 0, 0);
    assert!(!template.contains('<'), "{template}");
    assert!(template.contains("gS_blue_str0"));
}

#[test]
fn replacement_keys_are_isolated_between_instruments_and_effects() {
    use crate::project::{
        ArrangementEdit, BsbEdit, BsbReplacementKey, BsbWidgetType, EffectEdit, MixerEdit,
        MixerTap, ProjectDocument, ProjectOperation,
    };
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../fixtures/sine.blue");
    assert!(doc.load_xml(xml, "iso.blue", "iso").ok);

    // Add a generic instrument (no BSB keys) and two BSB instruments.
    let add_bsb = |doc: &mut ProjectDocument| {
        let patch = doc.arrangement_patch(ArrangementEdit::AddBsb {});
        doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
        doc.instrument_targets().last().unwrap().id.clone()
    };
    let first_generic = doc.instrument_targets()[0].id.clone();
    assert_eq!(
        doc.instrument_replacement_keys(&first_generic).unwrap(),
        vec![]
    );
    let bsb_a = add_bsb(&mut doc);
    let bsb_b = add_bsb(&mut doc);
    for (target, widget_id, name) in [(&bsb_a, "w-alpha", "alpha"), (&bsb_b, "w-beta", "beta")] {
        let add = doc.arrangement_patch(ArrangementEdit::Bsb {
            target: target.clone(),
            edit: BsbEdit::AddWidget {
                parent: None,
                widget: widget_id.into(),
                kind: BsbWidgetType::Knob,
                x: 0,
                y: 0,
            },
        });
        doc.submit(ProjectOperation::Arrangement(add)).unwrap();
        let rename = doc.arrangement_patch(ArrangementEdit::Bsb {
            target: target.clone(),
            edit: BsbEdit::RenameWidget {
                widget: widget_id.into(),
                name: name.into(),
            },
        });
        doc.submit(ProjectOperation::Arrangement(rename)).unwrap();
    }
    let master = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|c| c.name == "Master")
        .unwrap()
        .id;
    let add_fx = doc.mixer_patch(MixerEdit::AddEffect {
        channel: master.clone(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::AddWidget {
                parent: None,
                widget: "w-gamma".into(),
                kind: BsbWidgetType::HSlider,
                x: 0,
                y: 0,
            },
        }],
    });
    doc.submit(ProjectOperation::Mixer(add_fx)).unwrap();
    let fx_id = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|c| c.id == master)
        .unwrap()
        .pre[0]
        .id
        .clone();
    let rename_fx = doc.mixer_patch(MixerEdit::EditEffect {
        target: fx_id.clone(),
        edits: vec![EffectEdit::Widget {
            edit: BsbEdit::RenameWidget {
                widget: "w-gamma".into(),
                name: "gamma".into(),
            },
        }],
    });
    doc.submit(ProjectOperation::Mixer(rename_fx)).unwrap();

    assert_eq!(
        doc.instrument_replacement_keys(&bsb_a).unwrap(),
        vec![BsbReplacementKey {
            key: "alpha".into(),
            widget_kind: "Knob",
        }]
    );
    assert_eq!(
        doc.instrument_replacement_keys(&bsb_b).unwrap(),
        vec![BsbReplacementKey {
            key: "beta".into(),
            widget_kind: "Knob",
        }]
    );
    assert_eq!(
        doc.effect_replacement_keys(&fx_id).unwrap(),
        vec![BsbReplacementKey {
            key: "gamma".into(),
            widget_kind: "HSlider",
        }]
    );
}

#[test]
fn historical_widget_metadata_and_exact_steps_survive_canonical_reload() {
    let xml = r#"<graphicInterface>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" id="root" groupName="A &amp; B">
            <groupName>A &amp; B</groupName>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" id="label" uniqueId="label">
                <id>label</id><objectName>shared</objectName><label>Text</label>
            </bsbObject>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider">
                <id>bsb-0</id><objectName>shared</objectName><value>0.26</value>
                <bdresolution>0.250</bdresolution><resolution>0.5</resolution>
                <parameterName> Loud &amp; soft </parameterName>
            </bsbObject>
        </bsbObject></graphicInterface>"#;
    let tree = Widget::root(&Element::parse(xml).unwrap()).unwrap();
    let canonical = write(&tree);
    assert!(canonical.contains(r#"BSBGroup" uniqueId="root">"#));
    assert!(canonical.contains("<groupName>A &amp; B</groupName>"));
    assert!(canonical.contains(r#"uniqueId="label">"#));
    assert!(canonical.contains(r#"uniqueId="bsb-0">"#));
    assert!(!canonical.contains("<id>"));
    assert!(!canonical.contains("<resolution>"));
    assert!(canonical.contains("<value>0.25</value>"));
    assert!(canonical.contains("<bdresolution>0.250</bdresolution>"));
    assert!(canonical.contains("<parameterName> Loud &amp; soft </parameterName>"));
    assert_eq!(canonical, write(&tree.clone()));
    assert_eq!(
        canonical,
        write(&Widget::root(&Element::parse(&canonical).unwrap()).unwrap())
    );
}

#[test]
fn reject_conflicting_or_unconsumed_widget_metadata() {
    for (attributes, fields, suffix) in [
        (r#"id="one""#, "<id>two</id>", "/@id"),
        (
            r#"groupName="one""#,
            "<groupName>two</groupName>",
            "/@groupName",
        ),
        (r#"editEnabled="false""#, "", "/@editEnabled"),
        (r#"parameterName="unused""#, "", "/@parameterName"),
    ] {
        let xml = format!(
            r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" {attributes}>{fields}</bsbObject></graphicInterface>"#
        );
        let issue = Widget::root(&Element::parse(&xml).unwrap()).unwrap_err();
        assert!(issue.path.ends_with(suffix), "{issue:?}");
    }
    for fields in [
        "<resolution>bad</resolution><bdresolution>0.5</bdresolution>",
        "<resolution>0.5</resolution><bdresolution>bad</bdresolution>",
        "<parameterName><nested/></parameterName>",
        "<id>same</id><id>same</id>",
    ] {
        let xml = format!(
            r#"<graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBVSlider">{fields}</bsbObject></graphicInterface>"#
        );
        assert!(
            Widget::root(&Element::parse(&xml).unwrap()).is_err(),
            "{fields}"
        );
    }
}
