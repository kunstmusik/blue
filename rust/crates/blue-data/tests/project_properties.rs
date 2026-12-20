use blue_data::project::{
    ChangeKind, ClojureDependency, EditError, ProjectDocument, ProjectOperation,
    ProjectPropertiesEdit, ProjectPropertiesPatch, ProjectPropertyField,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const CLOJURE: &str = "blue.clojure.project.ClojureProjectData";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "Project Properties.blue", "properties");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn dependency(coordinates: &str, version: &str) -> ClojureDependency {
    ClojureDependency {
        coordinates: coordinates.into(),
        version: version.into(),
    }
}

fn commit(
    doc: &mut ProjectDocument,
    edit: ProjectPropertiesEdit,
) -> blue_data::project::ProjectChange {
    let patch = doc.project_properties_patch(edit);
    doc.validate_project_properties(&patch).unwrap();
    doc.submit(ProjectOperation::ProjectProperties(patch))
        .unwrap()
        .unwrap()
}

fn reject(doc: &mut ProjectDocument, patch: ProjectPropertiesPatch, problem: EditError) {
    let revision = doc.revision();
    let state = doc.history_state();
    let xml = save(doc);
    assert_eq!(doc.validate_project_properties(&patch), Err(problem));
    assert_eq!(
        doc.submit(ProjectOperation::ProjectProperties(patch))
            .unwrap_err(),
        problem
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(save(doc), xml);
}

#[test]
fn information_render_and_media_edit_atomically_and_update_applicable_csd() {
    let input = XML.replace(
        "</blueData>",
        "<renderStartTime>0.5</renderStartTime></blueData>",
    );
    let mut doc = load(&input);
    let initial = save(&doc);
    let savepoint = doc.history_state();
    let before = doc.project_properties().unwrap();
    let edit = commit(
        &mut doc,
        ProjectPropertiesEdit {
            title: Some("Score & study".into()),
            author: Some("Example <Composer>".into()),
            notes: Some("First line\r\n\tIndented line".into()),
            sample_rate: Some("48000".into()),
            ksmps: Some("32".into()),
            channels: Some("4".into()),
            use_zero_db: Some(true),
            zero_db: Some("1.5".into()),
            disk_sample_rate: Some("96000".into()),
            disk_ksmps: Some("16".into()),
            disk_channels: Some("6".into()),
            disk_use_zero_db: Some(true),
            disk_zero_db: Some("2".into()),
            disk_entire: Some(true),
            filename: Some("Render plan.wav".into()),
            audio_in: Some(true),
            midi_out: Some(true),
            disk_warnings: Some(false),
            advanced: Some("--flag\n".into()),
            disk_complete_override: Some(true),
            media_folder: Some("My Media".into()),
            copy_to_media: Some(false),
            ..Default::default()
        },
    );
    assert_eq!(edit.kind, ChangeKind::ProjectProperties);
    assert_eq!(edit.inverse.live_edit(), None);
    assert_eq!(doc.revision(), 1);
    assert_ne!(doc.history_state(), savepoint);
    let current = doc.project_properties().unwrap();
    assert_eq!(current.notes, "First line\r\n\tIndented line");
    assert_eq!(current.media_folder, "My Media");
    assert!(!current.copy_to_media);
    assert!(current.disk_complete_override);
    assert_eq!(current.filename, "Render plan.wav");
    let rt = doc.to_csd().unwrap();
    assert!(rt.contains("sr=48000\nksmps=32\nnchnls=4\n0dbfs=1.5"));
    assert!(rt.contains("; \"Score & study\"\n; by Example <Composer>"));
    let disk = doc.to_disk_csd().unwrap();
    assert!(disk.contains("sr=96000\nksmps=16\nnchnls=6\n0dbfs=2"));
    assert!(disk.contains("i1\t0.0\t2\t440"));
    assert!(!rt.contains("i1\t0.0\t2\t440"));

    let authored = save(&doc);
    let reopened = load(&authored);
    assert_eq!(reopened.project_properties().unwrap(), current);
    assert_eq!(save(&reopened), authored);
    assert_eq!(reopened.to_disk_csd().unwrap(), disk);
    assert_eq!(reopened.to_csd().unwrap(), rt);
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(redo.kind, ChangeKind::ProjectProperties);
    assert_eq!(doc.project_properties().unwrap(), before);
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(save(&doc), initial);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), authored);
}

#[test]
fn changed_numeric_fields_and_coupled_transitions_validate_before_publication() {
    use ProjectPropertyField as Field;
    let input = XML
        .replace("<ksmps>64</ksmps>", "<ksmps>1050000000</ksmps>")
        .replace("<diskUseZeroDbFS>true", "<diskUseZeroDbFS>false")
        .replace("<diskZeroDbFS>1", "<diskZeroDbFS>invalid");
    let mut doc = load(&input);
    for (edit, field) in [
        (
            ProjectPropertiesEdit {
                title: Some("No partial commit".into()),
                sample_rate: Some("NaN".into()),
                ..Default::default()
            },
            Field::SampleRate,
        ),
        (
            ProjectPropertiesEdit {
                channels: Some("257".into()),
                ..Default::default()
            },
            Field::Channels,
        ),
        (
            ProjectPropertiesEdit {
                channels: Some("3\n".into()),
                ..Default::default()
            },
            Field::Channels,
        ),
        (
            ProjectPropertiesEdit {
                channels: Some("3".into()),
                ..Default::default()
            },
            Field::Ksmps,
        ),
        (
            ProjectPropertiesEdit {
                disk_ksmps: Some("0".into()),
                ..Default::default()
            },
            Field::DiskKsmps,
        ),
        (
            ProjectPropertiesEdit {
                disk_use_zero_db: Some(true),
                ..Default::default()
            },
            Field::DiskZeroDb,
        ),
    ] {
        let patch = doc.project_properties_patch(edit);
        reject(&mut doc, patch, EditError::InvalidProjectProperty(field));
    }

    commit(
        &mut doc,
        ProjectPropertiesEdit {
            channels: Some("3".into()),
            ksmps: Some("64".into()),
            disk_use_zero_db: Some(true),
            disk_zero_db: Some("2.5".into()),
            ..Default::default()
        },
    );
    let snapshot = doc.project_properties().unwrap();
    assert_eq!(snapshot.channels, "3");
    assert_eq!(snapshot.ksmps, "64");
    assert!(snapshot.disk_use_zero_db);
    assert_eq!(snapshot.disk_zero_db, "2.5");
}

#[test]
fn legacy_values_aliases_and_retained_fields_survive_other_edits_and_replay() {
    let input = XML
        .replace(
            "<sampleRate>44100</sampleRate>",
            "<sampleRate>legacy-rate</sampleRate>",
        )
        .replace(
            "</projectProperties>",
            "<copyToMediaFolderOnImport>false</copyToMediaFolderOnImport>\
             <commandLine>legacy realtime</commandLine>\
             <diskCommandLine>legacy disk</diskCommandLine>\
             <oFormat>legacy format</oFormat><audioOutput>legacy output</audioOutput>\
             </projectProperties>",
        );
    let mut doc = load(&input);
    let original = save(&doc);
    let before = doc.project_properties().unwrap();
    assert!(!before.copy_to_media);
    commit(
        &mut doc,
        ProjectPropertiesEdit {
            notes: Some("Edit unrelated text".into()),
            sample_rate: Some("legacy-rate".into()),
            ..Default::default()
        },
    );
    assert_eq!(doc.project_properties().unwrap().sample_rate, "legacy-rate");
    for legacy_field in [
        "<commandLine>legacy realtime</commandLine>",
        "<diskCommandLine>legacy disk</diskCommandLine>",
        "<oFormat>legacy format</oFormat>",
        "<audioOutput>legacy output</audioOutput>",
        "<copyToMediaFileOnImport>false</copyToMediaFileOnImport>",
    ] {
        assert!(save(&doc).contains(legacy_field));
    }
    let repaired = commit(
        &mut doc,
        ProjectPropertiesEdit {
            sample_rate: Some("48000".into()),
            ..Default::default()
        },
    );
    assert!(doc.to_csd().unwrap().contains("sr=48000"));
    let redo = doc.replay(&repaired.inverse).unwrap();
    assert_eq!(doc.project_properties().unwrap().sample_rate, "legacy-rate");
    assert!(doc.to_csd().unwrap_err().message.contains("sample rate"));
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.project_properties().unwrap().sample_rate, "48000");
    assert_eq!(load(&original).project_properties().unwrap(), before);
}

#[test]
fn dependency_presence_order_and_legacy_spellings_survive_undo_and_reload() {
    let mut doc = load(XML);
    assert_eq!(doc.project_properties().unwrap().clojure_dependencies, None);
    let original = save(&doc);
    let first = commit(
        &mut doc,
        ProjectPropertiesEdit {
            clojure_dependencies: Some(vec![dependency("org.example/notes", "1.0.0")]),
            ..Default::default()
        },
    );
    assert!(doc.project().unwrap().has_clojure_dependencies());
    assert!(save(&doc).contains(CLOJURE));
    let empty = commit(
        &mut doc,
        ProjectPropertiesEdit {
            clojure_dependencies: Some(vec![]),
            ..Default::default()
        },
    );
    assert!(!doc.project().unwrap().has_clojure_dependencies());
    assert_eq!(
        load(&save(&doc))
            .project_properties()
            .unwrap()
            .clojure_dependencies,
        Some(vec![])
    );
    doc.replay(&empty.inverse).unwrap();
    doc.replay(&first.inverse).unwrap();
    assert_eq!(doc.project_properties().unwrap().clojure_dependencies, None);
    assert_eq!(save(&doc), original);

    let legacy = format!(
        r#"<pluginData><blueDataObject bdoType="{CLOJURE}">
        <clojureLibraryEntry><coordinates>old unclassified</coordinates><version>?</version></clojureLibraryEntry>
        <clojureLibraryEntry><coordinates>org.example/notes</coordinates><version>1.0.0</version></clojureLibraryEntry>
        </blueDataObject></pluginData>"#
    );
    let mut doc = load(&XML.replace("</blueData>", &format!("{legacy}</blueData>")));
    let reordered = vec![
        dependency("org.example/notes", "1.0.1"),
        dependency("old unclassified", "?"),
    ];
    commit(
        &mut doc,
        ProjectPropertiesEdit {
            clojure_dependencies: Some(reordered.clone()),
            ..Default::default()
        },
    );
    assert_eq!(
        load(&save(&doc))
            .project_properties()
            .unwrap()
            .clojure_dependencies,
        Some(reordered.clone())
    );
    let mut invalid = reordered;
    invalid.push(dependency("old unclassified", "1"));
    let patch = doc.project_properties_patch(ProjectPropertiesEdit {
        clojure_dependencies: Some(invalid),
        ..Default::default()
    });
    reject(
        &mut doc,
        patch,
        EditError::InvalidProjectProperty(ProjectPropertyField::ClojureCoordinates),
    );
}

#[test]
fn property_patches_are_named_and_rejections_cannot_drop_redo() {
    let mut doc = load(XML);
    let edit = ProjectPropertiesEdit {
        title: Some("Next".into()),
        ..Default::default()
    };
    let stale = doc.project_properties_patch(edit.clone());
    let foreign = load(XML).project_properties_patch(edit.clone());
    let change = commit(&mut doc, edit);
    let redo = doc.replay(&change.inverse).unwrap();
    let state = doc.history_state();
    reject(&mut doc, stale, EditError::StaleRevision);
    reject(&mut doc, foreign, EditError::WrongDocument);
    let bad = doc.project_properties_patch(ProjectPropertiesEdit {
        notes: Some("NUL\0".into()),
        ..Default::default()
    });
    reject(&mut doc, bad, EditError::InvalidProjectText);
    let no_change = doc.project_properties_patch(ProjectPropertiesEdit {
        title: Some("Two phrases".into()),
        ..Default::default()
    });
    assert!(
        doc.submit(ProjectOperation::ProjectProperties(no_change))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.history_state(), state);
    doc.replay(&redo.inverse).unwrap();

    let patch = doc.project_properties_patch(ProjectPropertiesEdit {
        disk_sample_rate: Some("48000".into()),
        clojure_dependencies: Some(vec![dependency("org/lib", "1.0")]),
        ..Default::default()
    });
    let wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(wire["edit"]["diskSampleRate"], "48000");
    assert_eq!(
        serde_json::from_value::<ProjectPropertiesPatch>(wire.clone()).unwrap(),
        patch
    );
    for invalid in [
        serde_json::json!(["No positional edits"]),
        serde_json::json!({"title":null}),
        serde_json::json!({"commandLine":"retained legacy field"}),
        serde_json::json!({"clojureDependencies":[["org/lib","1.0"]]}),
    ] {
        let mut candidate = wire.clone();
        candidate["edit"] = invalid;
        assert!(serde_json::from_value::<ProjectPropertiesPatch>(candidate).is_err());
    }
    assert!(
        serde_json::from_str::<ProjectPropertiesEdit>(r#"{"title":"first","title":"second"}"#)
            .is_err()
    );
}
