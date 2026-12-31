//! The Score quantizer belongs to the authored line, not the manual dial.
use super::*;

#[test]
fn exact_scale_keeps_the_cut_seed_and_raw_slope_through_install_and_reload() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    // Turn at the tempo change. The descending segment lasts one second.
    let effect = automated_line(
        &doc,
        &manual_gain_study().replace("0.75", "0.37"),
        "0.10",
        r#"<linePoint x="0" y="0"/><linePoint x="2" y="0.6"/><linePoint x="4" y="0"/>"#,
    );
    paste(&mut doc, effect);
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_eq!(lane.binding.resolution(), "0.10");
    assert_eq!(lane.automation.curve, EngineCurve::Linear);
    // Binary64 0.3 is just below the exact third step. Only the first
    // value is snapped. Interpolation resumes at the original ordinate.
    assert_eq!(
        lane.automation.points,
        [(0., 0.2), (0., 0.3), (1., 0.6), (2., 0.)]
    );
    let mut candidate = doc
        .live_mixer_routing_with_inserted_gain(&cold, &plan)
        .unwrap();
    let active = candidate
        .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
        .unwrap();
    assert_eq!(active.inserted_gain_automation(), Some(&lane));

    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains(r#"bdresolution="0.10""#));
    let reopened = load(&saved, "cold-gain");
    let id = lane.binding.parameter_id();
    let fresh = reopened.to_realtime_engine_plan().unwrap();
    let writer = fresh
        .controls
        .iter()
        .find(|c| c.parameter_id == id)
        .unwrap();
    assert_eq!(writer.resolution, "0.10");
    assert_eq!(writer.value, 0.2);
    assert_eq!(writer.automation.as_ref(), Some(&lane.automation));
    let snapshot = reopened.automation_snapshot();
    let parameter = snapshot.parameters.iter().find(|p| p.id == id).unwrap();
    assert_eq!(parameter.fixed, 0.37);
    let evaluation = parameter.evaluation_curve();
    for (beat, amount) in [(1., 0.2), (1.5, 0.4), (2., 0.6), (3., 0.3), (4., 0.)] {
        assert_eq!(evaluation.value_at(&parameter.points, beat), amount);
    }
}

#[test]
fn stepped_unit_grids_hold_across_tempo_changes_with_the_original_decimal_scale() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    let stepped = automated(&doc, &manual_gain_study())
        .xml()
        .replace(r#"curve="LINEAR""#, r#"curve="STEP""#)
        .replace(r#"bdresolution="-1""#, r#"bdresolution="0.25""#);
    let effect = doc.detached_effect_transfer(&stepped).unwrap();
    paste(&mut doc, effect);
    let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
    assert_eq!(lane.binding.resolution(), "0.25");
    assert_eq!(lane.automation.curve, EngineCurve::Step);
    assert_eq!(lane.automation.points, [(0., 0.75), (2., 0.25)]);
}

#[test]
fn unity_must_be_on_the_exact_grid_with_room_for_the_descending_bias() {
    let (mut doc, _) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    // At 0.30 the first descending values reach 1.2 even though both
    // authored endpoints lie in the unit interval.
    for (grid, supported) in [
        ("0.30", false),
        ("0.100000000000001", false),
        ("1.01", false),
        ("1E-15", false),
        ("5E-13", false),
        ("1E-12", true),
        ("0.0100", true),
        ("1", true),
    ] {
        let effect = automated_line(
            &doc,
            &manual_gain_study(),
            grid,
            r#"<linePoint x="0" y="1"/><linePoint x="4" y="0"/>"#,
        );
        let change = paste(&mut doc, effect);
        let saved = doc.project().unwrap().save_xml();
        assert_eq!(
            cold.project_inserted_gain_automation(&plan, &doc).is_some(),
            supported,
            "{grid}"
        );
        assert_eq!(
            doc.live_mixer_routing_with_inserted_gain(&cold, &plan)
                .is_ok(),
            supported,
            "{grid}"
        );
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        doc.replay(&change.inverse).unwrap();
    }
}

#[test]
fn inactive_decimal_text_survives_a_continuous_tempo_split() {
    let (mut doc, _) = empty(&study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    for grid in ["0.00", "-1.50"] {
        let effect = automated_line(
            &doc,
            &manual_gain_study(),
            grid,
            r#"<linePoint x="0" y="0.75"/><linePoint x="4" y="0.25"/>"#,
        );
        let change = paste(&mut doc, effect);
        let lane = cold.project_inserted_gain_automation(&plan, &doc).unwrap();
        assert_eq!(lane.binding.resolution(), grid);
        assert_eq!(lane.automation.points, [(0., 0.625), (1., 0.5), (2., 0.25)]);
        doc.replay(&change.inverse).unwrap();
    }
}

#[test]
fn descending_quantization_requires_a_normal_slope_on_the_engine_clock() {
    let (mut doc, _) = empty(&manual_gain_study());
    let plan = doc.to_realtime_engine_plan().unwrap();
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    // Unit tempo: 1 / 1e308 is subnormal. The point after the render
    // range still determines the falling segment in that range.
    for (grid, end, supported) in [
        ("0.10", "1e307", true),
        ("0.10", "1e308", false),
        ("-1.50", "1e308", true),
    ] {
        let effect = automated_line(
            &doc,
            &manual_gain_study(),
            grid,
            &format!(r#"<linePoint x="0" y="1"/><linePoint x="{end}" y="0"/>"#),
        );
        let change = paste(&mut doc, effect);
        assert_eq!(
            cold.project_inserted_gain_automation(&plan, &doc).is_some(),
            supported,
            "{grid} over {end} beats"
        );
        doc.replay(&change.inverse).unwrap();
    }
}
