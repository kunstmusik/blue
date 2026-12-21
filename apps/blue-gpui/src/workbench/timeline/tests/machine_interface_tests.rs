use super::*;
use blue_data::project::{BsbKind, BsbWidget, MachineSound};
use gpui::MouseButton;

const BASE: &str = include_str!("../../../../../../rust/fixtures/project-udos.blue");

fn trial_project() -> String {
    fn machine(start: u32) -> String {
        format!(
            r#"<soundObject type="Machine"><name>Same Name</name><outputMode>AUDIO</outputMode>
        <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false"><name>Private</name>
          <instrumentText>kGain = &lt;gain&gt; * &lt;accent&gt;</instrumentText>
          <graphicInterface editEnabled="false"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="controls">
              <x>8</x><y>8</y><groupName>Private Controls</groupName><width>20</width><height>20</height>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="gain-slider">
                <objectName>gain</objectName><x>8</x><y>8</y><automationAllowed>true</automationAllowed><value>0.25</value>
              </bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="accent-slider">
                <objectName>accent</objectName><x>8</x><y>38</y><automationAllowed>true</automationAllowed><value>0.25</value>
              </bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="private-caption" version="2">
                <x>12</x><y>74</y><label>Private</label>
              </bsbObject>
            </bsbObject>
          </bsbObject></graphicInterface>
          <parameterList>
            <parameter uniqueId="same-gain" name="gain" min="0" max="1" value="0.25"/>
            <parameter uniqueId="same-accent" name="accent" min="0" max="1" value="0.25" automationEnabled="true">
              <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>
            </parameter>
          </parameterList>
          <presetGroup name="Presets" currentPresetUniqueId="soft">
            <preset name="Soft" uniqueId="soft"><setting name="gain">ver2:0.25</setting></preset>
            <preset name="Loud" uniqueId="loud"><setting name="gain">ver2:0.8</setting></preset>
          </presetGroup>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
        <comment/></soundObject>"#
        )
    }
    BASE.replace(
        r#"<soundLayer name="Layer 1"/>"#,
        &format!(
            r#"<soundLayer name="Layer 1">{}{}</soundLayer>"#,
            machine(0),
            machine(4),
        ),
    )
    .replacen(
        "</blueData>",
        "<renderStartTime>1</renderStartTime></blueData>",
        1,
    )
}

fn sounds(project: &Entity<ProjectEditor>, cx: &App) -> [MachineSound; 2] {
    let doc = project.read(cx).history().unwrap().document();
    let groups = doc.keyed_score_timeline();
    [0, 1].map(|i| {
        doc.machine_sound(&groups[0].layers[0].objects[i].key.to_opaque_id())
            .unwrap()
    })
}

#[gpui::test]
fn machine_interface_recall_and_private_automation_resolve_one_placement(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, &trial_project());
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    view.update(|window, cx| {
        let area = shell.read(cx).area.clone();
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(440.), window, cx)
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("machine-private-interface").is_some());
    let original = cx.read(|cx| sounds(&project, cx));

    click(&mut view, "bsb-presets");
    click(&mut view, "bsb-preset-loud");
    let recalled = cx.read(|cx| sounds(&project, cx));
    assert_eq!(
        recalled[0].interface.selected_preset_id.as_deref(),
        Some("loud")
    );
    assert_eq!(recalled[0].parameters[0].value, 0.8);
    assert_eq!(recalled[1], original[1]);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), recalled);

    let accent = view.debug_bounds("bsb-stop-1").unwrap();
    let at = point(accent.left() + accent.size.width * 0.85, accent.center().y);
    view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    view.dispatch_action(crate::zoom::ZoomIn);
    view.run_until_parked();
    view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), recalled);

    let accent = view.debug_bounds("bsb-stop-1").unwrap();
    let at = point(accent.left() + accent.size.width * 0.85, accent.center().y);
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let changed = cx.read(|cx| sounds(&project, cx));
    assert_eq!(changed[1], original[1]);
    let accent = changed[0]
        .parameters
        .iter()
        .find(|param| param.name == "accent")
        .unwrap();
    assert!(
        accent
            .points
            .iter()
            .any(|point| point.x == 0.5 && point.y > 0.7)
    );

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let xml = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let (_reopen, _, reopened, _view) = setup(cx, &xml);
    assert_eq!(cx.read(|cx| sounds(&reopened, cx)), changed);
}

fn nested_widgets(sound: &MachineSound) -> &[BsbWidget] {
    let BsbKind::Group { children, .. } = &sound.interface.widgets[0].kind else {
        panic!("Machine group");
    };
    children
}

#[gpui::test]
fn machine_interface_copies_and_pastes_in_the_selected_nested_group(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &trial_project());
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    view.update(|window, cx| {
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(440.), window, cx)
        });
    });
    view.run_until_parked();
    let original = cx.read(|cx| sounds(&project, cx));
    let canvas_before = view.debug_bounds("bsb-performance").unwrap().size;

    click(&mut view, "bsb-edit-mode");
    let editing = cx.read(|cx| sounds(&project, cx));
    assert!(editing[0].interface_edit_enabled);
    let design = view.debug_bounds("bsb-design-canvas").unwrap().origin;
    let group = design + point(px(34.), px(20.));
    let modifiers = Modifiers::none();
    view.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: group,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: group,
        modifiers,
        click_count: 2,
    });
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-crumb-0").is_some());

    let design = view.debug_bounds("bsb-design-canvas").unwrap().origin;
    view.simulate_click(design + point(px(22.), px(82.)), modifiers);
    view.run_until_parked();
    let (copy, paste) = if cfg!(target_os = "macos") {
        ("cmd-c", "cmd-v")
    } else {
        ("ctrl-c", "ctrl-v")
    };
    view.simulate_keystrokes(copy);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), editing);

    view.simulate_click(design + point(px(220.), px(180.)), modifiers);
    view.run_until_parked();
    view.simulate_keystrokes(paste);
    view.run_until_parked();
    let pasted = cx.read(|cx| sounds(&project, cx));
    assert_eq!(pasted[1], original[1]);
    let old_widgets = nested_widgets(&original[0]);
    let new_widgets = nested_widgets(&pasted[0]);
    assert_eq!(new_widgets.len(), old_widgets.len() + 1);
    assert_eq!(&new_widgets[..old_widgets.len()], old_widgets);
    let duplicate = new_widgets.last().unwrap();
    assert_ne!(duplicate.id, "private-caption");
    assert_eq!((duplicate.x, duplicate.y), (220, 180));
    assert!(matches!(&duplicate.kind, BsbKind::Label { label, .. } if label == "Private"));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), editing);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| sounds(&project, cx)), pasted);
    click(&mut view, "bsb-edit-mode");
    let canvas_after = view.debug_bounds("bsb-performance").unwrap().size;
    assert!(canvas_after.width > canvas_before.width);
    assert!(canvas_after.height > canvas_before.height);
}

#[gpui::test]
fn machine_interface_uses_authored_edit_mode_and_persists_toggles(cx: &mut TestAppContext) {
    let xml = trial_project().replacen(
        r#"<graphicInterface editEnabled="false">"#,
        r#"<graphicInterface editEnabled="true">"#,
        1,
    );
    let (dir, _, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    assert!(view.debug_bounds("bsb-design-canvas").is_some());
    let original = cx.read(|cx| sounds(&project, cx));
    assert!(original[0].interface_edit_enabled);
    assert!(!original[0].edit_enabled);

    click(&mut view, "bsb-edit-mode");
    assert!(view.debug_bounds("bsb-performance").is_some());
    let changed = cx.read(|cx| sounds(&project, cx));
    assert!(!changed[0].interface_edit_enabled);
    assert!(!changed[0].edit_enabled);
    assert_eq!(changed[1], original[1]);

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-design-canvas").is_some());
    assert_eq!(cx.read(|cx| sounds(&project, cx)), original);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("bsb-performance").is_some());

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let xml = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    let (_reopen, _, reopened, mut next) = setup(cx, &xml);
    click(&mut next, FIRST);
    assert!(next.debug_bounds("bsb-performance").is_some());
    assert_eq!(cx.read(|cx| sounds(&reopened, cx)), changed);
}

#[gpui::test]
fn machine_interface_has_no_write_surface_in_a_read_only_project(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = crate::test_support::open_score(cx, &trial_project(), false);
    assert!(cx.read(|cx| shell.read(cx).score_panel().is_none()));
    assert!(view.debug_bounds("machine-private-interface").is_none());
}

#[gpui::test]
fn machine_interface_relative_controls_start_from_sampled_automation(cx: &mut TestAppContext) {
    let xml = trial_project()
        .replacen(
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel""#,
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBCheckBox" uniqueId="check">
                <objectName>armed</objectName><x>8</x><y>100</y><label>Armed</label>
                <selected>false</selected><automationAllowed>true</automationAllowed>
              </bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="knob" version="2">
                <objectName>sustain</objectName><x>8</x><y>125</y>
                <minimum>0</minimum><maximum>1</maximum><value>0.1</value><knobWidth>52</knobWidth>
                <automationAllowed>true</automationAllowed>
              </bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel""#,
            1,
        )
        .replacen(
            "</parameterList>",
            r#"<parameter uniqueId="check-param" name="armed" min="0" max="1" value="0" automationEnabled="true">
                <line min="0" max="1" version="2"><linePoint x="0" y="1"/><linePoint x="1" y="1"/></line>
              </parameter>
              <parameter uniqueId="knob-param" name="sustain" min="0" max="1" value="0.1" automationEnabled="true">
                <line min="0" max="1" version="2"><linePoint x="0" y="0.8"/><linePoint x="1" y="0.8"/></line>
              </parameter></parameterList>"#,
            1,
        );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    view.update(|window, _| window.activate_window());
    click(&mut view, FIRST);
    view.update(|window, cx| {
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(440.), window, cx)
        });
    });
    view.run_until_parked();
    let original = cx.read(|cx| sounds(&project, cx));
    let midpoint = |sound: &MachineSound, name: &str| {
        sound
            .parameters
            .iter()
            .find(|parameter| parameter.name == name)
            .and_then(|parameter| parameter.points.iter().find(|point| point.x == 0.5))
            .map(|point| point.y)
    };
    assert!(
        original[0]
            .parameters
            .iter()
            .any(|p| p.name == "armed" && p.value == 0.)
    );
    assert!(
        original[0]
            .parameters
            .iter()
            .any(|p| p.name == "sustain" && p.value == 0.1)
    );
    assert_eq!(midpoint(&original[0], "armed"), None);
    click(&mut view, "bsb-stop-2");
    let toggled = cx.read(|cx| sounds(&project, cx));
    assert_eq!(midpoint(&toggled[0], "armed"), Some(0.));

    view.simulate_keystrokes("tab up");
    view.run_until_parked();
    let nudged = cx.read(|cx| sounds(&project, cx));
    assert_eq!(midpoint(&nudged[0], "sustain"), Some(0.81));
    assert_eq!(nudged[1], original[1]);
}
