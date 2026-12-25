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
