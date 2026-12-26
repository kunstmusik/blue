use super::{
    Control, Draft, Edit, Generator, JMaskContent, JMaskGenerationMode, JMaskGenerator,
    JMaskParameter, Key, Kind, form,
};
use blue_data::project::{JMaskDistribution, JMaskTable, JMaskTablePoint};

fn content(generator: JMaskGenerator) -> JMaskContent {
    JMaskContent {
        seed_used: true,
        seed: "13".into(),
        generation_mode: JMaskGenerationMode::Current,
        parameters: vec![JMaskParameter {
            generator,
            ..Default::default()
        }],
    }
}

fn key(controls: &[Control], selector: &str) -> Option<Key> {
    controls.iter().find_map(|control| match &control.kind {
        Kind::Row(children) | Kind::Section(children) => key(children, selector),
        _ if control.key.selector() == selector => Some(control.key),
        _ => None,
    })
}

fn edit(settings: &mut JMaskContent, selector: &str, edit: Edit<'_>) -> Result<(), String> {
    let draft = Draft::new(settings.clone(), false);
    form::apply(settings, key(&draft.controls[0], selector).unwrap(), edit)
}

#[test]
fn jmask_projection_keeps_inactive_probability_slots_and_tables() {
    let mut settings = content(Generator::Probability.create(0));
    edit(
        &mut settings,
        "jmask-generator-distribution-0",
        Edit::Select(4),
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-generator-sigma-source-0",
        Edit::Select(1),
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-generator-sigma-point-1-0",
        Edit::Text("0.25"),
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-generator-sigma-source-0",
        Edit::Select(0),
    )
    .unwrap();
    edit(&mut settings, "jmask-generator-sigma-0", Edit::Text("0.2")).unwrap();
    edit(
        &mut settings,
        "jmask-generator-distribution-0",
        Edit::Select(5),
    )
    .unwrap();
    let before = settings.clone();
    assert!(edit(&mut settings, "jmask-generator-alpha-0", Edit::Text("NaN")).is_err());
    assert_eq!(settings, before);

    let JMaskGenerator::Probability { settings } = &settings.parameters[0].generator else {
        panic!("Probability")
    };
    assert_eq!(settings.selected_index, 5);
    let JMaskDistribution::Gaussian {
        sigma,
        sigma_table,
        sigma_table_enabled,
        ..
    } = &settings.generators[4]
    else {
        panic!("Gaussian")
    };
    assert_eq!(*sigma, 0.2);
    assert_eq!(sigma_table.points[1].value, 0.25);
    assert!(!sigma_table_enabled);
}

#[test]
fn jmask_projection_reorders_list_values_and_retains_disabled_modifiers() {
    let mut settings = content(JMaskGenerator::ItemList {
        list_type: 1,
        index: 1,
        direction: 1,
        list_items: vec![1., 3.],
    });
    edit(&mut settings, "jmask-generator-items-add-0", Edit::Click).unwrap();
    edit(
        &mut settings,
        "jmask-generator-items-item-2-0",
        Edit::Text("2"),
    )
    .unwrap();
    edit(&mut settings, "jmask-generator-items-up-2-0", Edit::Click).unwrap();
    edit(&mut settings, "jmask-generator-items-up-1-0", Edit::Click).unwrap();
    edit(
        &mut settings,
        "jmask-generator-items-remove-2-0",
        Edit::Click,
    )
    .unwrap();
    assert_eq!(
        settings.parameters[0].generator,
        JMaskGenerator::ItemList {
            list_type: 1,
            index: 1,
            direction: 1,
            list_items: vec![2., 1.],
        }
    );

    edit(
        &mut settings,
        "jmask-generator-items-remove-1-0",
        Edit::Click,
    )
    .unwrap();
    assert_eq!(
        settings.parameters[0].generator,
        JMaskGenerator::ItemList {
            list_type: 1,
            index: 0,
            direction: 1,
            list_items: vec![2.],
        }
    );

    edit(
        &mut settings,
        "jmask-accumulator-accumulator-0",
        Edit::Click,
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-accumulator-initial-value-0",
        Edit::Text("3"),
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-accumulator-accumulator-0",
        Edit::Click,
    )
    .unwrap();
    let accumulator = settings.parameters[0].accumulator.as_ref().unwrap();
    assert!(!accumulator.enabled);
    assert_eq!(accumulator.initial_value, 3.);
}

#[test]
fn jmask_large_tables_index_only_one_page_and_keep_off_page_edits() {
    let table = JMaskTable {
        points: (0..300)
            .map(|index| JMaskTablePoint {
                time: index as f64 / 300.,
                value: 0.,
            })
            .collect(),
        ..Default::default()
    };
    let settings = content(JMaskGenerator::Segment { table });
    let mut draft = Draft::new(settings, false);
    let fields = draft.fields();
    let first_point = key(&draft.controls[0], "jmask-generator-table-point-0-0").unwrap();
    let position = draft.field_index(super::Field::JMask(first_point)).unwrap();
    assert_eq!(fields[position].1, "0");
    assert!(fields.len() < 40);
    assert!(key(&draft.controls[0], "jmask-generator-table-point-16-0").is_none());

    form::apply(&mut draft.settings, first_point, Edit::Text("0.3")).unwrap();
    let next = key(&draft.controls[0], "jmask-generator-table-page-1-0").unwrap();
    next.click(&mut draft.settings, &mut draft.pages).unwrap();
    let mut draft = Draft::with_pages(draft.settings, draft.pages, true);
    let fields = draft.fields();
    assert!(fields.len() < 40);
    assert!(
        draft
            .field_index(super::Field::JMask(first_point))
            .is_none()
    );
    assert!(key(&draft.controls[0], "jmask-generator-table-point-16-0").is_some());
    let JMaskGenerator::Segment { table } = &draft.settings.parameters[0].generator else {
        panic!("Segment");
    };
    assert_eq!(table.points[0].value, 0.3);
}

#[test]
fn jmask_segment_numeric_fields_reopen_at_the_saved_normalized_point() {
    let mut table = JMaskTable::with_endpoints(0., 4., 1., 3.);
    table.points.insert(
        1,
        JMaskTablePoint {
            time: 0.4,
            value: 2.,
        },
    );
    let mut settings = content(JMaskGenerator::Segment { table });
    edit(
        &mut settings,
        "jmask-generator-table-time-1-0",
        Edit::Text("0.65"),
    )
    .unwrap();
    edit(
        &mut settings,
        "jmask-generator-table-point-1-0",
        Edit::Text("2.8"),
    )
    .unwrap();
    let point = super::SoundObjectEditor::jmask_segment_fields(settings);
    assert_eq!((point.time, point.value), (0.65, 2.8));
}

impl super::SoundObjectEditor {
    pub(in crate::workbench) fn jmask_segment_fields(settings: JMaskContent) -> JMaskTablePoint {
        let mut draft = Draft::new(settings, false);
        let fields = draft.fields();
        let number = |id| {
            let control = key(&draft.controls[0], id).unwrap();
            let index = draft.field_index(super::Field::JMask(control)).unwrap();
            fields[index].1.parse::<f64>().unwrap()
        };
        JMaskTablePoint {
            time: number("jmask-generator-table-time-1-0"),
            value: number("jmask-generator-table-point-1-0"),
        }
    }
}
