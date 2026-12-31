#![cfg(feature = "unified-library")]

use blue_host::libraries::{
    Client, Error, ExportScope, ImportStatus, LibraryType, NodeKind, Profile, RecoveryAction,
    ShareAccountState, ShareKey, ShareKind, ShareOutcome, ShareRequest, ShareResponse,
    SupportStatus,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INSTRUMENT: &str = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Pad 𝄞</name><instrumentText>out 0</instrumentText></instrument>"#;
const UNSUPPORTED_INST: &str = r#"<instrument type="blue.orchestra.UnknownFutureInstrument"><name>Legacy</name><custom attr="1">raw</custom></instrument>"#;

static NEXT_PROFILE: AtomicUsize = AtomicUsize::new(0);

struct TempProfile(PathBuf);

impl TempProfile {
    fn new() -> Self {
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = env::temp_dir().join(format!(
            "blue library test {} {created} {}",
            std::process::id(),
            NEXT_PROFILE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn paths(&self) -> Profile {
        Profile {
            database: self.0.join("blue_libraries.sqlite"),
            legacy: self.0.join(".blue"),
            state: self.0.join("blue-libraries-state.json"),
        }
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn invalid_profile_path_is_rejected_before_open() {
    let temp = TempProfile::new();
    let mut profile = temp.paths();
    profile.database = PathBuf::from("relative.sqlite");
    let error = Client::open(&profile, Arc::default()).err().unwrap();
    assert!(matches!(error, Error::Configuration(_)));
    assert!(!profile.state.exists());
}

#[test]
fn round_trips_crud_search_payloads_and_reopen() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();

    let (mut client, initial) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(client.get_snapshot().unwrap(), initial);
    assert!(initial.migration_warning.is_none());

    let root = client.get_root(LibraryType::Instrument).unwrap();
    assert_eq!(root.node_kind, NodeKind::Root);
    assert!(client.list_children(&root.id).unwrap().is_empty());

    let folder = client
        .create_folder(LibraryType::Instrument, &root.id, "Pads")
        .unwrap();
    let item = client
        .create_item(LibraryType::Instrument, &folder.id, "Báss 𝄞", INSTRUMENT)
        .unwrap();
    let renamed = client
        .rename_node(&item.id, item.revision, "Báss 𝄞 revised")
        .unwrap();
    assert_eq!(item.id, renamed.id);
    assert!(renamed.revision > item.revision);

    let stale = client.rename_node(&item.id, item.revision, "Stale");
    assert!(matches!(stale, Err(Error::Rejected(_))));

    let committed = client.get_snapshot().unwrap();
    assert!(committed.content_revision > initial.content_revision);
    assert_eq!(committed.item_counts.instrument, 1);
    assert_eq!(
        client.list_children(&folder.id).unwrap(),
        std::slice::from_ref(&renamed)
    );
    let page = client.list_children_page(&folder.id, 0, 1).unwrap();
    assert_eq!(page.nodes, std::slice::from_ref(&renamed));
    assert!(!page.has_more);

    let payload = client.get_item_payload(&item.id).unwrap();
    assert_eq!(payload.node_id, item.id);
    assert_eq!(payload.payload_xml, INSTRUMENT);
    assert_eq!(payload.support_status, SupportStatus::Supported);
    assert_eq!(payload.raw_hash.len(), 8);
    assert_eq!(payload.canonical_content_hash.len(), 8);

    let found = client.search_items("REVISED", None, 0, 10).unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].node, renamed);
    assert_eq!(
        found.items[0].breadcrumb,
        vec!["Instrument Library", "Pads", "Báss 𝄞 revised"]
    );
    assert!(
        client
            .search_items("revised", Some(LibraryType::Udo), 0, 10)
            .unwrap()
            .items
            .is_empty()
    );
    client.close().unwrap();

    let (mut reopened, snapshot) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(snapshot, committed);
    assert_eq!(reopened.get_root(LibraryType::Instrument).unwrap(), root);
    // Match the persisted key with fullwidth letters and a decomposed accent.
    let found = reopened
        .search_items("ＢＡ\u{301}ＳＳ", None, 0, 10)
        .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].node, renamed);
    assert_eq!(reopened.list_children(&folder.id).unwrap(), [renamed]);
    assert_eq!(reopened.get_item_payload(&item.id).unwrap(), payload);
    reopened.close().unwrap();
}

#[test]
fn finds_persisted_library_names_across_unicode_table_updates() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let name = "Pad \u{a7f1}\u{209d}";
    let item = client
        .create_item(LibraryType::Instrument, &root.id, name, INSTRUMENT)
        .unwrap();
    client.close().unwrap();

    // Reproduce the key written by Unicode 16 independently of the current
    // writer. Unicode 17 and 18 add decompositions for these two characters.
    let db = rusqlite::Connection::open(&profile.database).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE library_nodes SET search_name = ?1 WHERE id = ?2",
            ["pad \u{a7f1}\u{209d}", &item.id],
        )
        .unwrap(),
        1
    );
    drop(db);

    let (mut reopened, _) = Client::open(&profile, Arc::default()).unwrap();
    let found = reopened.search_items(name, None, 0, 10).unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].node.id, item.id);
    assert_eq!(found.items[0].node.display_name, name);
    reopened.close().unwrap();
}

#[test]
fn guards_move_cycle_duplicate_reorder_and_delete() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();

    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let a = client
        .create_folder(LibraryType::Instrument, &root.id, "A")
        .unwrap();
    let b = client
        .create_folder(LibraryType::Instrument, &a.id, "B")
        .unwrap();
    let item = client
        .create_item(LibraryType::Instrument, &b.id, "Lead", INSTRUMENT)
        .unwrap();

    let cycle = client.move_node(&a.id, a.revision, &b.id, 0, None, None);
    assert!(matches!(cycle, Err(Error::Rejected(_))));

    let dup = client
        .duplicate_node(&a.id, a.revision, Some(&root.id), Some(0), None, None)
        .unwrap();
    assert_ne!(dup.id, a.id);
    let dup_children = client.list_children(&dup.id).unwrap();
    assert_eq!(dup_children.len(), 1);
    let dup_items = client.list_children(&dup_children[0].id).unwrap();
    assert_eq!(dup_items.len(), 1);
    assert_ne!(dup_items[0].id, item.id);

    let reordered = client.reorder_node(&a.id, a.revision, 0, None).unwrap();
    assert!(reordered.revision > a.revision);
    let updated = client
        .update_item(&item.id, item.revision, "Lead v2", INSTRUMENT)
        .unwrap();
    assert_eq!(updated.display_name, "Lead v2");

    let rev = client.get_snapshot().unwrap().content_revision;
    let ids = client.list_descendant_node_ids(&dup.id).unwrap();
    assert_eq!(ids.len(), 3);
    let wrong = client.delete_node(&dup.id, dup.revision, std::slice::from_ref(&dup.id), rev);
    assert!(matches!(wrong, Err(Error::Rejected(_))));
    let deleted = client
        .delete_node(&dup.id, dup.revision, &ids, rev)
        .unwrap();
    assert_eq!(deleted, ids);
    assert_eq!(client.get_snapshot().unwrap().item_counts.instrument, 1);
    client.close().unwrap();
}

#[test]
fn preserves_unsupported_xml_and_migrates_legacy_folder() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let legacy_xml = format!(
        r#"<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true"><instrumentCategory categoryName="Archive" isRoot="false">{UNSUPPORTED_INST}</instrumentCategory></instrumentCategory></instrumentLibrary>"#
    );
    fs::write(
        profile.legacy.join("userInstrumentLibrary.xml"),
        &legacy_xml,
    )
    .unwrap();

    let (mut client, snap) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(snap.item_counts.instrument, 1);
    assert!(snap.migration_warning.is_none());

    let root = client.get_root(LibraryType::Instrument).unwrap();
    let folders = client.list_children(&root.id).unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].display_name, "Archive");
    let items = client.list_children(&folders[0].id).unwrap();
    assert_eq!(items.len(), 1);
    let payload = client.get_item_payload(&items[0].id).unwrap();
    assert_eq!(payload.support_status, SupportStatus::Unsupported);
    assert_eq!(payload.payload_xml, UNSUPPORTED_INST);
    client.close().unwrap();

    let state_text = fs::read_to_string(&profile.state).unwrap();
    let state: Value = serde_json::from_str(&state_text).unwrap();
    assert_eq!(state["version"], 1);
    assert_eq!(state["legacyMigrationState"], "completed");
    assert_eq!(state["attemptStatus"], "idle");
}

#[test]
fn interrupted_migration_warns_without_rewriting_or_retrying() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    fs::write(
        profile.legacy.join("userInstrumentLibrary.xml"),
        format!(r#"<instrumentLibrary><instrumentCategory categoryName="Root">{INSTRUMENT}</instrumentCategory></instrumentLibrary>"#),
    ).unwrap();
    let state = json!({
        "version": 1, "legacyMigrationState": "never", "attemptStatus": "inProgress",
        "lastAttemptAt": "2026-01-02T00:00:00.000Z", "lastImportBatchId": null,
        "lastResultKind": "none", "lastError": null, "knownBackups": []
    })
    .to_string();
    fs::write(&profile.state, &state).unwrap();
    let (_, snap) = Client::open(&profile, Arc::default()).unwrap();
    assert!(snap.migration_warning.unwrap().contains("interrupted"));
    assert_eq!(snap.item_counts.instrument, 0);
    assert_eq!(fs::read_to_string(&profile.state).unwrap(), state);
}

#[test]
fn automatic_migration_persists_pipeline_failure_after_a_source_commits() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    let (client, _) = Client::open(&profile, Arc::default()).unwrap();
    client.close().unwrap();
    fs::remove_file(&profile.state).unwrap();
    fs::create_dir(&profile.legacy).unwrap();
    fs::write(
        profile.legacy.join("userInstrumentLibrary.xml"),
        format!(r#"<instrumentLibrary><instrumentCategory categoryName="Root">{INSTRUMENT}</instrumentCategory></instrumentLibrary>"#),
    ).unwrap();
    let db = rusqlite::Connection::open(&profile.database).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_finish BEFORE UPDATE ON import_batches
         BEGIN SELECT RAISE(ABORT, 'batch finalization failed'); END;",
    )
    .unwrap();
    let (client, snap) = Client::open(&profile, Arc::default()).unwrap();
    let warning = snap.migration_warning.unwrap();
    assert!(warning.contains("batch finalization failed"), "{warning}");
    assert_eq!(snap.item_counts.instrument, 1);
    client.close().unwrap();
    let state: Value = serde_json::from_slice(&fs::read(&profile.state).unwrap()).unwrap();
    assert_eq!(state["legacyMigrationState"], "failed");
    assert_eq!(state["attemptStatus"], "idle");
    assert_eq!(state["lastResultKind"], "pipelineFailure");
    assert_eq!(state["lastError"], warning);
    db.execute_batch("DROP TRIGGER fail_finish").unwrap();
    let (_, reopened) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(reopened.migration_warning, Some(warning));
    assert_eq!(reopened.item_counts.instrument, 1);
}

#[test]
fn unwritable_migration_state_still_reports_failure() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(temp.0.join("blue-libraries-state.json.tmp")).unwrap();
    let (_, snap) = Client::open(&profile, Arc::default()).unwrap();
    assert!(
        snap.migration_warning
            .unwrap()
            .contains("Could not save migration state")
    );
    assert!(!profile.state.exists());
}

#[test]
fn legacy_containers_accept_trimmed_boolean_tokens_and_reject_direct_text() {
    let temp = TempProfile::new();
    let (mut client, _) = Client::open(&temp.paths(), Arc::default()).unwrap();
    let path = temp.0.join("input.xml");
    let valid = format!(
        r#"<instrumentLibrary>
        <instrumentCategory categoryName="Root" isRoot=" TrUe ">
          <instrumentCategory categoryName="Nested" isRoot=" FALSE ">{INSTRUMENT}</instrumentCategory>
        </instrumentCategory>
    </instrumentLibrary>"#
    );
    fs::write(&path, &valid).unwrap();
    let preview = client.preview_import(std::slice::from_ref(&path)).unwrap();
    assert_eq!(preview.sources[0].error, None);
    assert_eq!(preview.sources[0].item_count, 1);
    for (xml, expected) in [
        (
            valid.replace(
                "<instrumentLibrary>",
                r#"<instrumentLibrary xmlns="urn:foreign">"#,
            ),
            "namespace",
        ),
        (valid.replace(" TrUe ", "1"), "Invalid boolean"),
        (valid.replace(" FALSE ", " True "), "structural position"),
        (
            valid.replace("</instrumentLibrary>", "lost</instrumentLibrary>"),
            "direct text",
        ),
        (
            valid.replace(INSTRUMENT, &format!("{INSTRUMENT}<![CDATA[lost]]>")),
            "direct text",
        ),
    ] {
        fs::write(&path, xml).unwrap();
        let preview = client.preview_import(std::slice::from_ref(&path)).unwrap();
        let error = preview.sources[0].error.as_deref().unwrap();
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(client.get_snapshot().unwrap().item_counts.instrument, 0);
}

#[test]
fn java_sound_object_folders_preserve_order_and_archive_paths_on_round_trip() {
    let temp = TempProfile::new();
    let path = temp.0.join("nested.xml");
    let first = r#"<soundObject type="blue.soundObject.GenericScore"><name>Intro</name><subjectiveDuration>2</subjectiveDuration><score>i1 0 2</score></soundObject>"#;
    let last = first.replace("Intro", "Outro");
    let archived = r#"<soundObject type="future.Sound"><name>Old</name><!--keep--><data><![CDATA[a < b]]></data></soundObject>"#;
    let original = format!(
        r#"<soundObjectLibrary><category categoryName="SoundObject Library">{first}<category categoryName="Empty"></category><instrumentCategory categoryName="A &amp; B"><effectCategory categoryName="Inside"><udoCategory categoryName="Inner">{archived}</udoCategory></effectCategory></instrumentCategory>{last}<udoCategory categoryName="A &amp; B"></udoCategory></category></soundObjectLibrary>"#
    );
    fs::write(&path, &original).unwrap();
    let (mut client, before) = Client::open(&temp.paths(), Arc::default()).unwrap();
    let preview = client.preview_import(std::slice::from_ref(&path)).unwrap();
    let source = &preview.sources[0];
    assert_eq!(source.error, None);
    assert_eq!(source.library_type, Some(LibraryType::SoundObject));
    assert_eq!(
        (
            source.folder_count,
            source.item_count,
            source.unsupported_count
        ),
        (5, 3, 1)
    );
    assert!(source.diagnostics.iter().any(|d| d.code == "L-ARCHIVE" && d.path.starts_with(
        "/soundObjectLibrary/category[1]/instrumentCategory[1]/effectCategory[1]/udoCategory[1]/soundObject[1]"
    )));
    let result = client
        .apply_import(&preview.preview_token, &BTreeMap::new())
        .unwrap();
    assert_eq!(result.status, ImportStatus::Completed);
    assert_eq!(result.created_node_count, 8);
    assert_eq!(
        client.get_snapshot().unwrap().content_revision,
        before.content_revision + 1
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), original);

    let root = client.get_root(LibraryType::SoundObject).unwrap();
    let nodes = client.list_children(&root.id).unwrap();
    let repeated = client.preview_import(std::slice::from_ref(&path)).unwrap();
    let conflicts = &repeated.sources[0].folder_conflicts;
    assert_eq!(conflicts.len(), 2);
    let choices: BTreeMap<_, _> = conflicts
        .iter()
        .zip(nodes.iter().filter(|n| n.display_name == "A & B"))
        .map(|(conflict, folder)| (conflict.conflict_id.clone(), folder.id.clone()))
        .collect();
    assert_eq!(choices.len(), 2);
    let applied = client
        .apply_import(&repeated.preview_token, &choices)
        .unwrap();
    assert_eq!(applied.status, ImportStatus::Completed);
    assert_eq!(applied.created_node_count, 0);
    assert_eq!(client.list_children(&root.id).unwrap(), nodes);

    let canonical = original
        .replace("instrumentCategory", "category")
        .replace("effectCategory", "category")
        .replace("udoCategory", "category");
    let fresh = TempProfile::new();
    let profile = fresh.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let output = profile.legacy.join("soundObjectLibrary.xml");
    let export = client
        .preview_export(ExportScope::Current(LibraryType::SoundObject), &output)
        .unwrap();
    client.apply_export(&export.preview_token).unwrap();
    assert_eq!(fs::read_to_string(&output).unwrap(), canonical);

    // Automatic migration and a second startup must retain the same tree exactly once.
    let (reader, imported) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(imported.migration_warning, None);
    assert_eq!(imported.item_counts.sound_object, 3);
    reader.close().unwrap();
    let (mut reopened, snapshot) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(snapshot, imported);
    let again = fresh.0.join("again.xml");
    let export = reopened
        .preview_export(ExportScope::Current(LibraryType::SoundObject), &again)
        .unwrap();
    reopened.apply_export(&export.preview_token).unwrap();
    assert_eq!(fs::read_to_string(again).unwrap(), canonical);
}

#[test]
fn invalid_java_folders_refuse_the_entire_source_without_touching_existing_items() {
    let temp = TempProfile::new();
    let path = temp.0.join("invalid.xml");
    let (mut client, _) = Client::open(&temp.paths(), Arc::default()).unwrap();
    let root = client.get_root(LibraryType::SoundObject).unwrap();
    let existing = client
        .create_folder(LibraryType::SoundObject, &root.id, "Keep")
        .unwrap();
    let before = client.get_snapshot().unwrap();
    let wrap = |child: &str| {
        format!(
            r#"<soundObjectLibrary><category categoryName="Root"><category categoryName="Valid"/>{child}</category></soundObjectLibrary>"#
        )
    };
    for xml in [
        r#"<soundObjectLibrary><instrumentCategory categoryName="Root"/></soundObjectLibrary>"#.to_owned(),
        r#"<effectsLibrary><effectCategory categoryName="Root"><udoCategory categoryName="Wrong"/></effectCategory></effectsLibrary>"#.to_owned(),
        wrap(r#"<effectCategory categoryName=" " />"#),
        wrap(r#"<udoCategory categoryName=" A "/>"#),
        wrap(r#"<category categoryName="&#xFEFF;A"/>"#),
        wrap(r#"<instrumentCategory categoryName="A"><xml:soundObject type="future.Sound"/></instrumentCategory>"#),
        wrap(r#"<instrumentCategory categoryName="A"><soundObject xmlns="urn:alien" type="future.Sound"/></instrumentCategory>"#),
        wrap(r#"<instrumentCategory categoryName="A" isRoot="false"/>"#),
        wrap(r#"<udoCategory categoryName="A">lost</udoCategory>"#),
        wrap(r#"<effectCategory xmlns="urn:alien" categoryName="A"/>"#),
        wrap(r#"<xml:effectCategory categoryName="A"/>"#),
        wrap(r#"<unknownCategory categoryName="A"/>"#),
        wrap(&format!(r#"<instrumentCategory categoryName="A">{INSTRUMENT}</instrumentCategory>"#)),
    ] {
        fs::write(&path, &xml).unwrap();
        let preview = client.preview_import(std::slice::from_ref(&path)).unwrap();
        assert!(preview.sources[0].error.is_some(), "{xml}");
        let result = client.apply_import(&preview.preview_token, &BTreeMap::new()).unwrap();
        assert_eq!(result.status, ImportStatus::Failed);
        assert_eq!(result.created_node_count, 0);
        assert_eq!(client.get_snapshot().unwrap(), before);
        assert_eq!(client.list_children(&root.id).unwrap(), std::slice::from_ref(&existing));
        assert_eq!(fs::read_to_string(&path).unwrap(), xml);
    }
}

#[test]
fn sound_object_folder_depth_counts_aliases_and_canonical_categories_together() {
    let temp = TempProfile::new();
    let path = temp.0.join("nested.xml");
    let (mut client, before) = Client::open(&temp.paths(), Arc::default()).unwrap();
    for count in [128, 127] {
        let xml = format!(
            r#"<soundObjectLibrary><category categoryName="Root">{}<udoCategory categoryName="End"/>{}</category></soundObjectLibrary>"#,
            r#"<category categoryName="A">"#.repeat(count - 1),
            "</category>".repeat(count - 1)
        );
        fs::write(&path, xml).unwrap();
        let preview = client.preview_import(std::slice::from_ref(&path)).unwrap();
        let source = &preview.sources[0];
        if count == 127 {
            assert_eq!(source.error, None);
            assert_eq!(source.folder_count, 127);
            let result = client
                .apply_import(&preview.preview_token, &BTreeMap::new())
                .unwrap();
            assert_eq!(result.status, ImportStatus::Completed);
            let target = temp.0.join("deep.xml");
            let scope = ExportScope::Current(LibraryType::SoundObject);
            let plan = client.preview_export(scope, &target).unwrap();
            client.apply_export(&plan.preview_token).unwrap();
            let saved = fs::read_to_string(&target).unwrap();
            assert_eq!(saved.matches("<category ").count(), 128);
            let mut folder = client.get_root(LibraryType::SoundObject).unwrap();
            for _ in 0..127 {
                folder = client.list_children(&folder.id).unwrap().remove(0);
            }
            client
                .create_folder(LibraryType::SoundObject, &folder.id, "Too deep")
                .unwrap();
            assert!(
                client
                    .preview_export(scope, &target)
                    .unwrap_err()
                    .to_string()
                    .contains("depth")
            );
            assert_eq!(fs::read_to_string(&target).unwrap(), saved);
        } else {
            assert!(source.error.as_deref().unwrap().contains("depth"));
            assert_eq!(client.get_snapshot().unwrap(), before);
        }
    }
}

#[test]
fn export_rejects_changed_xml_even_when_revision_and_counts_still_match() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let item = client
        .create_item(LibraryType::Instrument, &root.id, "Pad", INSTRUMENT)
        .unwrap();
    let path = temp.0.join("out.xml");
    fs::write(&path, "original").unwrap();
    let preview = client
        .preview_export(ExportScope::Current(LibraryType::Instrument), &path)
        .unwrap();
    rusqlite::Connection::open(&profile.database)
        .unwrap()
        .execute(
            "UPDATE library_item_payloads SET payload_xml = ?1 WHERE node_id = ?2",
            [INSTRUMENT.replace("out 0", "out 1"), item.id],
        )
        .unwrap();
    assert_eq!(
        client.get_snapshot().unwrap().content_revision,
        preview.content_revision
    );
    let err = client.apply_export(&preview.preview_token).unwrap_err();
    assert!(matches!(err, Error::Rejected(message) if message.contains("contents")));
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
}

#[test]
fn manual_import_handles_duplicates_aliases_and_export_round_trips() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();

    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    client
        .create_item(LibraryType::Instrument, &root.id, "Pad", INSTRUMENT)
        .unwrap();

    let import_path = temp.0.join("import.xml");
    let different = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Pad</name><instrumentText>out 1</instrumentText></instrument>"#;
    let import_xml = format!(
        r#"<instrumentLibrary><instrumentCategory categoryName="Instrument Library" isRoot="true">{INSTRUMENT}{different}</instrumentCategory></instrumentLibrary>"#
    );
    fs::write(&import_path, import_xml).unwrap();

    let preview = client.preview_import(&[import_path]).unwrap();
    assert_eq!(preview.sources.len(), 1);
    assert_eq!(preview.sources[0].exact_duplicate_count, 1);
    assert_eq!(preview.sources[0].alias_conflict_count, 1);
    let result = client
        .apply_import(&preview.preview_token, &BTreeMap::new())
        .unwrap();
    assert_eq!(result.status, ImportStatus::Completed);
    assert_eq!(result.exact_duplicate_count, 1);
    assert_eq!(result.alias_count, 1);
    assert_eq!(result.created_node_count, 1);

    let export_file = temp.0.join("out.xml");
    let export_preview = client
        .preview_export(ExportScope::Current(LibraryType::Instrument), &export_file)
        .unwrap();
    assert!(!export_preview.outputs[0].overwrites_existing);
    client.apply_export(&export_preview.preview_token).unwrap();
    let exported = fs::read_to_string(&export_file).unwrap();
    assert!(exported.contains("<instrumentLibrary>"));
    assert!(exported.contains(INSTRUMENT));

    let export_dir = temp.0.join("all");
    fs::create_dir(&export_dir).unwrap();
    let all_preview = client
        .preview_export(ExportScope::All, &export_dir)
        .unwrap();
    assert_eq!(all_preview.outputs.len(), 4);
    client.apply_export(&all_preview.preview_token).unwrap();
    assert!(export_dir.join("userInstrumentLibrary.xml").is_file());
    assert!(export_dir.join("effectsLibrary.xml").is_file());

    for name in [
        "program-settings.json",
        "desktop-settings.json",
        "window-layout.json",
    ] {
        let path = temp.0.join(name);
        fs::write(&path, b"settings").unwrap();
        assert!(matches!(
            client.preview_export(ExportScope::Current(LibraryType::Instrument), &path),
            Err(Error::Rejected(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), b"settings");
    }
    let refused = client.preview_export(
        ExportScope::Current(LibraryType::Instrument),
        &profile.database,
    );
    assert!(matches!(refused, Err(Error::Rejected(_))));
    client.close().unwrap();
}

#[test]
fn recovery_handles_lease_refusal_fresh_backup_and_cancel() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();

    let cancelled = Arc::new(AtomicBool::new(true));
    let err = Client::open(&profile, cancelled).err().unwrap();
    assert!(matches!(err, Error::Cancelled));

    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    client
        .create_item(LibraryType::Instrument, &root.id, "Seed", INSTRUMENT)
        .unwrap();

    let locked = Client::recover(&profile, Arc::default(), RecoveryAction::Fresh);
    assert!(matches!(locked, Err(Error::Rejected(_))));
    client.close().unwrap();

    let backup = temp.0.join("backup.sqlite");
    fs::copy(&profile.database, &backup).unwrap();

    fs::write(&profile.database, b"not a sqlite database").unwrap();
    let (restored, snap) =
        Client::recover(&profile, Arc::default(), RecoveryAction::Restore(&backup)).unwrap();
    assert_eq!(snap.item_counts.instrument, 1);
    restored.close().unwrap();

    fs::write(&profile.database, b"not a sqlite database").unwrap();
    let (fresh, snap) = Client::recover(&profile, Arc::default(), RecoveryAction::Fresh).unwrap();
    assert_eq!(snap.item_counts.instrument, 0);
    fresh.close().unwrap();
}

struct RecordedRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: String,
}

enum Reply {
    Json(u16, Value, Vec<(&'static str, &'static str)>),
    Redirect(u16, &'static str),
    DropConnection,
}

struct LoopbackServer {
    origin: String,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    recorded: Arc<Mutex<Vec<RecordedRequest>>>,
}

impl LoopbackServer {
    fn start(handler: impl Fn(&RecordedRequest) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_ref = Arc::clone(&recorded);

        let handle = thread::spawn(move || {
            while !stop_flag.load(Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let Some(req) = read_http_request(&mut stream) else {
                    continue;
                };
                let reply = handler(&req);
                recorded_ref.lock().unwrap().push(req);
                match reply {
                    Reply::DropConnection => {
                        drop(stream);
                    }
                    Reply::Redirect(status, location) => {
                        let resp = format!(
                            "HTTP/1.1 {status} Found\r\nLocation: {location}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Reply::Json(status, value, extra_headers) => {
                        let body = value.to_string();
                        let mut head = format!(
                            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n",
                            body.len()
                        );
                        for (k, v) in extra_headers {
                            head.push_str(&format!("{k}: {v}\r\n"));
                        }
                        head.push_str("\r\n");
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(body.as_bytes());
                    }
                }
            }
        });

        Self {
            origin,
            stop,
            handle: Some(handle),
            recorded,
        }
    }

    fn requests(&self) -> Vec<(String, String, String)> {
        self.recorded
            .lock()
            .unwrap()
            .iter()
            .map(|r| {
                let cookie = r
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                (r.method.clone(), r.target.clone(), cookie)
            })
            .collect()
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<RecordedRequest> {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };
    let head = String::from_utf8_lossy(&data[..header_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let val = v.trim().to_owned();
            if k.eq_ignore_ascii_case("content-length") {
                content_length = val.parse().unwrap_or(0);
            }
            headers.push((k.trim().to_owned(), val));
        }
    }
    let body_start = header_end + 4;
    while data.len() - body_start < content_length {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
    }
    let body = String::from_utf8_lossy(&data[body_start..body_start + content_length]).into_owned();
    Some(RecordedRequest {
        method,
        target,
        headers,
        body,
    })
}

fn author_json() -> Value {
    json!({
        "id": "u1",
        "name": "Ada",
        "username": "ada",
    })
}

fn summary_json(id: u32, name: &str, created_at: &str) -> Value {
    json!({
        "kind": "instrument",
        "id": id,
        "name": name,
        "description": "Shared synth",
        "blueType": "blue.orchestra.GenericInstrument",
        "createdAt": created_at,
        "category": { "id": 10, "name": "Pads" },
        "author": author_json(),
    })
}

fn open_share_client(temp: &TempProfile, origin: &str) -> (Client, Profile) {
    let profile = temp.paths();
    let _ = fs::create_dir(&profile.legacy);
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    client.set_loopback_share_origin(origin).unwrap();
    let opened = client.share(ShareRequest::Open).unwrap().unwrap();
    assert!(matches!(opened, ShareResponse::Open(_)));
    (client, profile)
}

#[test]
fn share_rejects_non_loopback_origins() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    for bad in [
        "https://127.0.0.1:8080",
        "http://localhost:8080",
        "http://127.0.0.1:8080/api",
        "http://example.com:80",
    ] {
        assert!(matches!(
            client.set_loopback_share_origin(bad),
            Err(Error::Configuration(_))
        ));
    }
    client.close().unwrap();
}

#[test]
fn share_browse_import_publish_remove_and_sign_out_round_trip() {
    let server = LoopbackServer::start(|req| {
        let path = req.target.split('?').next().unwrap_or(&req.target);
        match (req.method.as_str(), path) {
            ("GET", "/api/blueshare/v1/instrument/categories") => Reply::Json(
                200,
                json!({
                    "items": [
                        { "id": 20, "kind": "instrument", "parentId": 10, "name": "Warm", "description": null },
                        { "id": 10, "kind": "instrument", "parentId": null, "name": "Pads", "description": "Root" },
                    ]
                }),
                vec![],
            ),
            ("GET", "/api/blueshare/v1/instrument/resources") => Reply::Json(
                200,
                json!({
                    "items": [
                        summary_json(2, "Pad Two", "2026-01-02T00:00:00.000Z"),
                        summary_json(1, "Pad One", "2026-01-01T00:00:00.000Z"),
                    ],
                    "nextBeforeId": null,
                }),
                vec![],
            ),
            ("GET", "/api/blueshare/v1/instrument/latest") => Reply::Json(
                200,
                json!({
                    "items": [
                        summary_json(2, "Pad Two", "2026-01-02T00:00:00.000Z"),
                        summary_json(1, "Pad One", "2026-01-01T00:00:00.000Z"),
                    ]
                }),
                vec![],
            ),
            ("GET", "/api/blueshare/v1/instrument/resources/1") => {
                let mut detail = summary_json(1, "Pad One", "2026-01-01T00:00:00.000Z");
                detail
                    .as_object_mut()
                    .unwrap()
                    .insert("xml".into(), json!(INSTRUMENT));
                Reply::Json(200, detail, vec![])
            }
            ("POST", "/api/blueshare/v1/session") => Reply::Json(
                200,
                json!({ "user": author_json(), "expiresAt": "2027-01-01T00:00:00.000Z" }),
                vec![
                    ("Set-Cookie", "sid=secret; Path=/; HttpOnly"),
                    ("Set-Cookie", "bad=domain; Domain=example.com; Path=/"),
                    ("Set-Cookie", "bad=sec; Path=/; Secure"),
                    ("Set-Cookie", "scoped=1; Path=/api/blueshare/v1"),
                ],
            ),
            ("POST", "/api/blueshare/v1/instrument/resources") => {
                let body: Value = serde_json::from_str(&req.body).unwrap();
                assert_eq!(body["categoryId"], 10);
                let mut detail = summary_json(
                    99,
                    body["name"].as_str().unwrap(),
                    "2026-02-01T00:00:00.000Z",
                );
                detail
                    .as_object_mut()
                    .unwrap()
                    .insert("xml".into(), body["xml"].clone());
                Reply::Json(201, detail, vec![])
            }
            ("GET", "/api/blueshare/v1/instrument/mine") => Reply::Json(
                200,
                json!({
                    "items": [summary_json(99, "Pad 𝄞", "2026-02-01T00:00:00.000Z")],
                    "nextBeforeId": null,
                }),
                vec![],
            ),
            ("DELETE", "/api/blueshare/v1/instrument/resources/99") => Reply::Json(
                200,
                json!({ "kind": "instrument", "id": 99, "removed": true, "alreadyRemoved": false }),
                vec![],
            ),
            ("DELETE", "/api/blueshare/v1/instrument/resources/100") => Reply::Json(
                410,
                json!({ "error": { "code": "RESOURCE_REMOVED" } }),
                vec![],
            ),
            ("DELETE", "/api/blueshare/v1/session") => {
                Reply::Json(200, json!({ "signedOut": true }), vec![])
            }
            _ => Reply::Json(404, json!({ "error": { "code": "NOT_FOUND" } }), vec![]),
        }
    });

    let temp = TempProfile::new();
    let (mut client, _) = open_share_client(&temp, &server.origin);

    let cats = client
        .share(ShareRequest::Categories {
            kind: ShareKind::Instrument,
        })
        .unwrap()
        .unwrap();
    let ShareResponse::Categories(cats) = cats else {
        panic!()
    };
    assert_eq!(cats.iter().map(|c| c.id).collect::<Vec<_>>(), vec![10, 20]);

    assert!(matches!(
        client
            .share(ShareRequest::List {
                kind: ShareKind::Instrument,
                category_id: None,
                before_id: None,
            })
            .unwrap()
            .unwrap(),
        ShareResponse::Page(page) if page.items.len() == 2
    ));
    assert!(matches!(
        client
            .share(ShareRequest::Latest {
                kind: ShareKind::Instrument,
            })
            .unwrap()
            .unwrap(),
        ShareResponse::Page(page) if page.items.len() == 2
    ));

    let imported = client
        .share(ShareRequest::Import {
            key: ShareKey {
                kind: ShareKind::Instrument,
                id: 1,
            },
        })
        .unwrap()
        .unwrap();
    let ShareResponse::Imported(imported) = imported else {
        panic!()
    };
    let node = client.get_node(&imported.node_id).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let folders = client.list_children(&root.id).unwrap();
    assert_eq!(folders[0].display_name, "Imported Instruments");
    assert_eq!(node.parent_id.as_deref(), Some(folders[0].id.as_str()));

    let account = client
        .share(ShareRequest::SignIn {
            email: "ada@example.test".into(),
            password: "pw".into(),
        })
        .unwrap()
        .unwrap();
    assert!(matches!(
        account,
        ShareResponse::Account(a) if a.state == ShareAccountState::SignedIn
    ));

    // Stale revision rejected before upload.
    assert!(matches!(
        client
            .share(ShareRequest::Prepare {
                kind: ShareKind::Instrument,
                node_id: node.id.clone(),
                expected_revision: node.revision + 5,
            })
            .unwrap(),
        Err(err) if err.code == "invalid-request"
    ));

    let prepared = client
        .share(ShareRequest::Prepare {
            kind: ShareKind::Instrument,
            node_id: node.id.clone(),
            expected_revision: node.revision,
        })
        .unwrap()
        .unwrap();
    let ShareResponse::Prepared(source) = prepared else {
        panic!()
    };
    let published = client
        .share(ShareRequest::Publish {
            source_token: source.source_token,
            category_id: 10,
            name: "Pad 𝄞".into(),
            description: Some("Notes".into()),
        })
        .unwrap()
        .unwrap();
    assert!(matches!(published, ShareResponse::Published(r) if r.id == 99));

    assert!(matches!(
        client
            .share(ShareRequest::Mine {
                kind: ShareKind::Instrument,
                before_id: None,
            })
            .unwrap()
            .unwrap(),
        ShareResponse::Page(p) if p.items.len() == 1 && p.items[0].id == 99
    ));
    assert!(matches!(
        client
            .share(ShareRequest::Remove {
                key: ShareKey {
                    kind: ShareKind::Instrument,
                    id: 99,
                },
            })
            .unwrap()
            .unwrap(),
        ShareResponse::Removed {
            removed: true,
            already_removed: false,
            ..
        }
    ));
    assert!(matches!(
        client
            .share(ShareRequest::Remove {
                key: ShareKey {
                    kind: ShareKind::Instrument,
                    id: 100,
                },
            })
            .unwrap()
            .unwrap(),
        ShareResponse::Removed {
            removed: true,
            already_removed: true,
            ..
        }
    ));
    assert!(matches!(
        client.share(ShareRequest::SignOut).unwrap().unwrap(),
        ShareResponse::SignedOut {
            remote_revocation_confirmed: true
        }
    ));

    // Confirm strict host-only cookies and path-length-descending ordering.
    let cookie_on_publish = server
        .requests()
        .into_iter()
        .find(|(m, t, _)| m == "POST" && t == "/api/blueshare/v1/instrument/resources")
        .unwrap()
        .2;
    assert_eq!(cookie_on_publish, "scoped=1; sid=secret");
    assert!(!cookie_on_publish.contains("bad="));

    client.close().unwrap();
}

#[test]
fn share_enforces_redirects_category_validation_terms_401_and_reconciliation_fences() {
    let drop_next_publish = Arc::new(AtomicBool::new(true));
    let drop_next_publish_srv = Arc::clone(&drop_next_publish);
    let server = LoopbackServer::start(move |req| {
        let path = req.target.split('?').next().unwrap_or(&req.target);
        match (req.method.as_str(), path) {
            ("GET", "/api/blueshare/v1/instrument/categories") => Reply::Json(
                200,
                json!({
                    "items": [
                        { "id": 1, "kind": "instrument", "parentId": 2, "name": "A", "description": null },
                        { "id": 2, "kind": "instrument", "parentId": 1, "name": "B", "description": null },
                    ]
                }),
                vec![],
            ),
            ("GET", "/api/blueshare/v1/effect/categories") => {
                Reply::Redirect(302, "http://127.0.0.1:9/elsewhere")
            }
            ("POST", "/api/blueshare/v1/session") => Reply::Json(
                200,
                json!({ "user": author_json() }),
                vec![("Set-Cookie", "sid=1; Path=/")],
            ),
            ("POST", "/api/blueshare/v1/instrument/resources") => {
                if drop_next_publish_srv.swap(false, Ordering::AcqRel) {
                    Reply::DropConnection
                } else {
                    Reply::Json(
                        403,
                        json!({ "error": { "code": "TERMS_NOT_ACCEPTED", "message": "raw secret" } }),
                        vec![],
                    )
                }
            }
            ("GET", "/api/blueshare/v1/instrument/mine") => {
                Reply::Json(200, json!({ "items": [], "nextBeforeId": null }), vec![])
            }
            ("DELETE", "/api/blueshare/v1/instrument/resources/5") => Reply::Json(
                401,
                json!({ "error": { "code": "SESSION_EXPIRED" } }),
                vec![],
            ),
            _ => Reply::Json(404, json!({ "error": { "code": "NOT_FOUND" } }), vec![]),
        }
    });

    let temp = TempProfile::new();
    let (mut client, _) = open_share_client(&temp, &server.origin);

    // Cycle in category hierarchy rejected.
    let err = client
        .share(ShareRequest::Categories {
            kind: ShareKind::Instrument,
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(err.code, "category_cycle");

    // 302 redirect rejected without following.
    let err = client
        .share(ShareRequest::Categories {
            kind: ShareKind::Effect,
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(err.code, "redirect_rejected");

    // Sign in, create item, prepare, and trigger dropped-write publish.
    client
        .share(ShareRequest::SignIn {
            email: "ada@example.test".into(),
            password: "pw".into(),
        })
        .unwrap()
        .unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let item = client
        .create_item(LibraryType::Instrument, &root.id, "Pad", INSTRUMENT)
        .unwrap();
    let ShareResponse::Prepared(source) = client
        .share(ShareRequest::Prepare {
            kind: ShareKind::Instrument,
            node_id: item.id.clone(),
            expected_revision: item.revision,
        })
        .unwrap()
        .unwrap()
    else {
        panic!()
    };

    let err = client
        .share(ShareRequest::Publish {
            source_token: source.source_token,
            category_id: 10,
            name: "Pad".into(),
            description: None,
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(err.outcome, Some(ShareOutcome::Unknown));

    // Close and reopen dialog: uncertain-publish fence MUST survive.
    client.share(ShareRequest::Close).unwrap().unwrap();
    client.share(ShareRequest::Open).unwrap().unwrap();
    let fenced = client
        .share(ShareRequest::Prepare {
            kind: ShareKind::Instrument,
            node_id: item.id.clone(),
            expected_revision: item.revision,
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(fenced.code, "reconciliation_required");

    // Reconciling via Mine clears the fence.
    client
        .share(ShareRequest::Mine {
            kind: ShareKind::Instrument,
            before_id: None,
        })
        .unwrap()
        .unwrap();
    let ShareResponse::Prepared(source2) = client
        .share(ShareRequest::Prepare {
            kind: ShareKind::Instrument,
            node_id: item.id.clone(),
            expected_revision: item.revision,
        })
        .unwrap()
        .unwrap()
    else {
        panic!()
    };

    // 403 TERMS_NOT_ACCEPTED projects fixed wording and never echoes server strings.
    let err = client
        .share(ShareRequest::Publish {
            source_token: source2.source_token,
            category_id: 10,
            name: "Pad".into(),
            description: None,
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(err.code, "TERMS_NOT_ACCEPTED");
    assert_eq!(err.status, Some(403));
    assert!(!err.message.contains("raw secret"));

    // 401 expires the session.
    let err = client
        .share(ShareRequest::Remove {
            key: ShareKey {
                kind: ShareKind::Instrument,
                id: 5,
            },
        })
        .unwrap()
        .unwrap_err();
    assert_eq!(err.status, Some(401));
    let ShareResponse::Account(acct) = client.share(ShareRequest::Account).unwrap().unwrap() else {
        panic!()
    };
    assert_eq!(acct.state, ShareAccountState::SignedOut);

    client.close().unwrap();
}

mod fixtures {
    pub mod historical_resources;
}

mod historical_resources {
    use super::*;
    use blue_data::project::ResourceKind;
    use fixtures::historical_resources::{EFFECT, ROLL, SYNTH, UDO, canonical};

    fn check_saved_item(profile: &Profile, id: &str, kind: ResourceKind, original: &str) {
        let (mut client, before) = Client::open(profile, Arc::default()).unwrap();
        let node = client.get_node(id).unwrap();
        let payload = client.get_item_payload(id).unwrap();
        assert_eq!(payload.support_status, SupportStatus::Supported);
        assert_eq!(payload.payload_xml, original);
        let xml = canonical(&payload.payload_xml, kind);
        assert_ne!(xml, original);
        assert!(!xml.contains("bsbParameterList"));
        match kind {
            ResourceKind::Instrument => {
                assert!(!xml.contains("uniqueNameManager"));
                assert!(xml.contains("<parameterList/>"));
                assert!(xml.contains("<name>Keys</name>"));
            }
            ResourceKind::Effect => {
                assert!(xml.contains("<parameterList>"));
                assert!(xml.contains(r#"uniqueId="level-id""#));
                assert!(xml.contains(r#"value="0.75""#));
                assert!(xml.contains("<code>  aout1 = ain1  </code>"));
            }
            ResourceKind::SoundObject => assert!(xml.contains("<timeUnit>6</timeUnit>")),
            ResourceKind::Udo => {
                assert!(xml.contains("<style>CLASSIC</style>"));
                assert!(xml.contains("<opcodeName>Invert</opcodeName>"));
                assert!(xml.contains("<outTypes>a</outTypes>"));
                assert!(xml.contains("<inTypes>a</inTypes>"));
                assert!(xml.contains("<codeBody>  aIn xin\n\txout -aIn\n </codeBody>"));
            }
            ResourceKind::Preset => unreachable!(),
        }
        let saved = client
            .update_item(id, node.revision, &node.display_name, &xml)
            .unwrap();
        let committed = client.get_snapshot().unwrap();
        assert_eq!(saved.revision, node.revision + 1);
        assert_eq!(committed.content_revision, before.content_revision + 1);
        let persisted = client.get_item_payload(id).unwrap();
        assert_eq!(persisted.support_status, SupportStatus::Supported);
        assert_eq!(persisted.payload_xml, xml);
        assert_eq!(persisted.raw_hash, payload.canonical_content_hash);
        assert_eq!(
            persisted.canonical_content_hash,
            payload.canonical_content_hash
        );

        let truncated = &xml[..xml.rfind("</").unwrap()];
        assert!(matches!(
            client.update_item(id, saved.revision, "Invalid replacement", truncated),
            Err(Error::Rejected(message)) if message.contains("Invalid XML")
        ));
        assert_eq!(client.get_snapshot().unwrap(), committed);
        client.close().unwrap();

        let (mut reopened, snapshot) = Client::open(profile, Arc::default()).unwrap();
        assert_eq!(snapshot, committed);
        assert_eq!(reopened.get_node(id).unwrap(), saved);
        let restored = reopened.get_item_payload(id).unwrap();
        assert_eq!(restored, persisted);
        assert_eq!(canonical(&restored.payload_xml, kind), xml);
        reopened.close().unwrap();
    }

    #[test]
    fn library_save_defaults_missing_udo_style_and_preserves_code_whitespace() {
        let temp = TempProfile::new();
        let profile = temp.paths();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let root = client.get_root(LibraryType::Udo).unwrap();
        let node = client
            .create_item(LibraryType::Udo, &root.id, "Invert", UDO)
            .unwrap();
        client.close().unwrap();
        check_saved_item(&profile, &node.id, ResourceKind::Udo, UDO);
    }

    #[test]
    fn raw_library_update_archives_well_formed_conflicts_for_exact_export() {
        let temp = TempProfile::new();
        let profile = temp.paths();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let root = client.get_root(LibraryType::Effect).unwrap();
        let item = client
            .create_item(LibraryType::Effect, &root.id, "Level", EFFECT)
            .unwrap();
        let before = client.get_snapshot().unwrap();
        // Unlike typed Blue Share imports, the raw store accepts an unsupported
        // but structurally intact resource for recovery by exact export.
        let conflict = EFFECT.replace("</effect>", "<parameterList/></effect>");
        let archived = client
            .update_item(&item.id, item.revision, "Archive", &conflict)
            .unwrap();
        assert_eq!(archived.revision, item.revision + 1);
        client.close().unwrap();

        let (mut reopened, snapshot) = Client::open(&profile, Arc::default()).unwrap();
        assert_eq!(snapshot.content_revision, before.content_revision + 1);
        assert_eq!(reopened.get_node(&item.id).unwrap(), archived);
        let payload = reopened.get_item_payload(&item.id).unwrap();
        assert_eq!(payload.support_status, SupportStatus::Unsupported);
        assert_eq!(payload.payload_xml, conflict);
        assert_eq!(payload.raw_hash, payload.canonical_content_hash);
        let path = temp.0.join("archive.xml");
        let preview = reopened
            .preview_export(ExportScope::Current(LibraryType::Effect), &path)
            .unwrap();
        reopened.apply_export(&preview.preview_token).unwrap();
        assert!(fs::read_to_string(path).unwrap().contains(&conflict));
        reopened.close().unwrap();
    }

    #[test]
    fn startup_preserves_legacy_synth_until_explicit_save() {
        let temp = TempProfile::new();
        let profile = temp.paths();
        fs::create_dir(&profile.legacy).unwrap();
        let source = profile.legacy.join("userInstrumentLibrary.xml");
        let library = format!(
            r#"<instrumentLibrary><instrumentCategory categoryName="Root" isRoot="true">{SYNTH}</instrumentCategory></instrumentLibrary>"#
        );
        fs::write(&source, &library).unwrap();
        let (mut client, snapshot) = Client::open(&profile, Arc::default()).unwrap();
        assert_eq!(snapshot.item_counts.instrument, 1);
        let root = client.get_root(LibraryType::Instrument).unwrap();
        let items = client.list_children(&root.id).unwrap();
        assert_eq!(items.len(), 1);
        client.close().unwrap();
        check_saved_item(&profile, &items[0].id, ResourceKind::Instrument, SYNTH);
        assert_eq!(fs::read_to_string(source).unwrap(), library);
    }

    #[test]
    fn share_import_validates_legacy_resources_before_library_publication() {
        for (kind, resource, blue_type, original, invalid) in [
            (
                ShareKind::Instrument,
                ResourceKind::Instrument,
                Some("blue.orchestra.BlueSynthBuilder"),
                SYNTH,
                SYNTH.replace("<bsbParameterList/>", "<bsbParameterList/><parameterList/>"),
            ),
            (
                ShareKind::Effect,
                ResourceKind::Effect,
                None,
                EFFECT,
                EFFECT.replace("</effect>", "<parameterList/></effect>"),
            ),
            (
                ShareKind::SoundObject,
                ResourceKind::SoundObject,
                Some("blue.soundObject.PianoRoll"),
                ROLL,
                ROLL.replace(">6<", ">0<"),
            ),
        ] {
            let server = LoopbackServer::start(move |req| {
                let route = serde_json::to_value(kind).unwrap();
                let prefix = format!("/api/blueshare/v1/{}/resources/", route.as_str().unwrap());
                let id = req
                    .target
                    .strip_prefix(&prefix)
                    .unwrap()
                    .parse::<u32>()
                    .unwrap();
                let mut detail = summary_json(id, "Legacy", "2026-01-01T00:00:00.000Z");
                detail["kind"] = route;
                detail["blueType"] = json!(blue_type);
                detail["xml"] = json!(if id == 1 { original } else { invalid.as_str() });
                Reply::Json(200, detail, vec![])
            });
            let temp = TempProfile::new();
            let (mut client, profile) = open_share_client(&temp, &server.origin);
            let import = |id| ShareRequest::Import {
                key: ShareKey { kind, id },
            };
            let ShareResponse::Imported(item) = client.share(import(1)).unwrap().unwrap() else {
                panic!("Expected a historical {kind:?} import");
            };
            let node = client.get_node(&item.node_id).unwrap();
            let snapshot = client.get_snapshot().unwrap();
            assert_eq!(snapshot.content_revision, item.content_revision);
            let error = client.share(import(2)).unwrap().unwrap_err();
            assert_eq!(error.code, "validation_failed");
            assert_eq!(error.outcome, Some(ShareOutcome::Rejected));
            assert_eq!(client.get_snapshot().unwrap(), snapshot);
            assert_eq!(client.get_node(&item.node_id).unwrap(), node);
            client.close().unwrap();
            check_saved_item(&profile, &item.node_id, resource, original);
        }
    }
}
