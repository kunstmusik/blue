//! Native half of rust/parity/library-interop.mjs. Ordinary Cargo tests need no Node installation.
#![cfg(feature = "unified-library")]

mod fixtures {
    pub mod historical_resources;
}

use blue_data::project::ResourceKind;
use blue_host::libraries::{
    Client, Error, ExportScope, ItemPayload, LibraryType, Profile, RecoveryAction, SupportStatus,
};
use fixtures::historical_resources::{EFFECT, ROLL, SYNTH, UDO, canonical};
use sha2::{Digest, Sha256};
use std::{
    env,
    fmt::Write as _,
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::Arc,
};

fn home() -> PathBuf {
    PathBuf::from(env::var_os("BLUE_INTEROP_TEMP").expect("missing disposable profile"))
}

fn profile() -> Profile {
    let home = home();
    Profile {
        database: home.join("blue_libraries.sqlite"),
        legacy: home.join(".blue"),
        state: home.join("blue-libraries-state.json"),
    }
}

fn bsb(index: u64, id: &str) -> ItemPayload {
    // Compare every persisted field, including both hashes, with the live Electron classifier.
    let bytes = fs::read(home().join(format!("instrument-{index}.json"))).unwrap();
    let mut expected: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    expected["nodeId"] = id.into();
    serde_json::from_value(expected).unwrap()
}

fn check_instrument(client: &mut Client, index: u64, name: &str, search: &str) -> String {
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let nodes = client.list_children(&root.id).unwrap();
    let [node] = &nodes[..] else {
        panic!("Expected a single instrument")
    };
    assert_eq!(node.revision, index + 1);
    let payload = client.get_item_payload(&node.id).unwrap();
    assert_eq!(node.display_name, name);
    assert_eq!(node.search_name, search);
    let expected = bsb(index, &node.id);
    assert_eq!(
        payload.raw_hash,
        expected.raw_hash,
        "revision {} raw hash",
        index + 1
    );
    assert_eq!(
        payload.canonical_content_hash,
        expected.canonical_content_hash,
        "revision {} canonical hash",
        index + 1
    );
    assert_eq!(payload, expected);
    node.id.clone()
}

#[test]
#[ignore = "requires the live Electron peer"]
fn edit_electron_item() {
    let profile = profile();
    let locked = Client::recover(&profile, Arc::default(), RecoveryAction::Fresh);
    assert!(
        matches!(locked, Err(Error::Rejected(message)) if message.contains("recovery is locked"))
    );
    let (mut client, snapshot) = Client::open(&profile, Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 1);
    // The Electron repository preserves display spelling. The Rust client first applies
    // NFKC to submitted names. Both persist NFKC lowercase search keys.
    let id = check_instrument(&mut client, 0, "Ｅlectron PaD 𝄞", "electron pad 𝄞");
    client
        .update_item(&id, 1, "Ｒust EdiT 𝄞", &bsb(1, &id).payload_xml)
        .unwrap();
    assert_eq!(
        check_instrument(&mut client, 1, "Rust EdiT 𝄞", "rust edit 𝄞"),
        id
    );
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn create_and_observe() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 0);
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let item = client
        .create_item(
            LibraryType::Instrument,
            &root.id,
            "Ｒust PaD 𝄞",
            &bsb(0, "").payload_xml,
        )
        .unwrap();
    println!("peer-ready");
    io::stdout().flush().unwrap();
    let mut line = String::new();
    io::stdin().read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "edited");
    assert!(matches!(
        client.update_item(&item.id, item.revision, "stale", &bsb(0, &item.id).payload_xml),
        Err(Error::Rejected(message)) if message == "Stale revision"
    ));
    assert_eq!(client.get_snapshot().unwrap().content_revision, 2);
    assert_eq!(
        check_instrument(&mut client, 1, "Ｅlectron EdiT 𝄞", "electron edit 𝄞"),
        item.id
    );
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn restore_backup() {
    let backup = home().join("backup.sqlite");
    let (mut client, snapshot) =
        Client::recover(&profile(), Arc::default(), RecoveryAction::Restore(&backup)).unwrap();
    assert_eq!(snapshot.content_revision, 2);
    check_instrument(&mut client, 1, "Rust EdiT 𝄞", "rust edit 𝄞");
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn reject_incomplete_backup() {
    let backup = home().join("backup.sqlite");
    let result = Client::recover(&profile(), Arc::default(), RecoveryAction::Restore(&backup));
    let error = result.err().expect("accepted an incomplete backup");
    assert!(
        error
            .to_string()
            .contains("Unrecognized or incomplete Unified Library schema"),
        "{error}"
    );
}

#[test]
#[ignore = "requires the live Electron peer"]
fn reject_open() {
    let error = Client::open(&profile(), Arc::default())
        .err()
        .expect("unexpected success");
    assert!(
        error
            .to_string()
            .contains(&env::var("BLUE_INTEROP_ERROR").unwrap()),
        "{error}"
    );
}

#[test]
#[ignore = "requires the live Electron peer"]
fn upgrade_machine() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 2);
    let root = client.get_root(LibraryType::SoundObject).unwrap();
    let node = client.list_children(&root.id).unwrap().pop().unwrap();
    let payload = client.get_item_payload(&node.id).unwrap();
    assert_eq!(payload.object_type, "blue.soundObject.Machine");
    assert_eq!(payload.metadata_revision, 2);
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn read_import() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.item_counts.instrument, 1);
    assert!(snapshot.migration_warning.is_none());
    check_instrument(&mut client, 0, "Nested Synth", "nested synth");
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn export_sound_objects() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.migration_warning, None);
    assert_eq!(snapshot.item_counts.sound_object, 3);
    let preview = client
        .preview_export(
            ExportScope::Current(LibraryType::SoundObject),
            &home().join("export.xml"),
        )
        .unwrap();
    client.apply_export(&preview.preview_token).unwrap();
    client.close().unwrap();
}

const HISTORICAL: [(LibraryType, ResourceKind, &str); 4] = [
    (LibraryType::Instrument, ResourceKind::Instrument, SYNTH),
    (LibraryType::Effect, ResourceKind::Effect, EFFECT),
    (LibraryType::SoundObject, ResourceKind::SoundObject, ROLL),
    (LibraryType::Udo, ResourceKind::Udo, UDO),
];

#[test]
#[ignore = "requires the live Electron peer"]
fn store_historical_items() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 0);
    for (library, _, xml) in HISTORICAL {
        let root = client.get_root(library).unwrap();
        let node = client
            .create_item(library, &root.id, "Legacy", xml)
            .unwrap();
        assert_eq!(client.get_item_payload(&node.id).unwrap().payload_xml, xml);
    }
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn reopen_historical_items() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 2 * HISTORICAL.len() as u64);
    for (library, kind, original) in HISTORICAL {
        let root = client.get_root(library).unwrap();
        let items = client.list_children(&root.id).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].revision, 2);
        let payload = client.get_item_payload(&items[0].id).unwrap();
        assert_eq!(payload.support_status, SupportStatus::Supported);
        assert_eq!(payload.payload_xml, canonical(original, kind));
        assert_eq!(canonical(&payload.payload_xml, kind), payload.payload_xml);
        let mut hash = String::with_capacity(64);
        for byte in Sha256::digest(payload.payload_xml.as_bytes()) {
            write!(hash, "{byte:02x}").unwrap();
        }
        assert_eq!(payload.raw_hash, hash);
        assert_eq!(payload.canonical_content_hash, payload.raw_hash);
    }
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn edit_electron_piano_roll() {
    use blue_data::project::{
        PianoRollEdit, ResourceFieldKey, ResourceOrigin, ResourceSource, read_resource_xml,
    };

    let id = fs::read_to_string(home().join("phrase-id")).unwrap();
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.item_counts.sound_object, 2);
    let node = client.get_node(&id).unwrap();
    let original = client.get_item_payload(&id).unwrap();
    let source = ResourceSource {
        kind: ResourceKind::SoundObject,
        origin: ResourceOrigin::Library,
        label: node.display_name.clone(),
        id_prefix: "library".into(),
    };
    let resource = read_resource_xml(&original.payload_xml, &source)
        .value
        .unwrap();
    let mut roll = resource.piano_roll_draft(id.clone()).unwrap();
    assert_eq!(roll.projection().notes[0].start, 0.5);
    let edit = PianoRollEdit::MoveNote {
        index: 0,
        start: 1.5,
        octave: 8,
        scale_degree: 2,
    };
    assert!(roll.apply(&id, 0, edit).unwrap());
    let xml = roll
        .edited_xml(&[(ResourceFieldKey::Name, "Variation".into())])
        .unwrap();
    let reloaded = read_resource_xml(&xml, &source).value.unwrap();
    assert_eq!(reloaded.save_xml(), xml);
    let saved = client
        .update_item(&id, node.revision, &node.display_name, &xml)
        .unwrap();
    assert_eq!(saved.revision, node.revision + 1);
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn edit_library_voice() {
    use blue_data::project::{
        ResourceFieldKey, ResourceOpcodeEdit, ResourceOrigin, ResourceSource, read_resource_xml,
    };

    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 1);
    let name = "Nested Synth";
    let id = check_instrument(&mut client, 0, name, "nested synth");
    let source = ResourceSource {
        kind: ResourceKind::Instrument,
        origin: ResourceOrigin::Library,
        label: name.into(),
        id_prefix: "library".into(),
    };
    let edit = |xml: &str, fields: &[(ResourceFieldKey, String)], factor, comments: &str| {
        let resource = read_resource_xml(xml, &source).value.unwrap();
        let [target] = <[_; 1]>::try_from(resource.bsb_opcodes().unwrap()).unwrap();
        let change = ResourceOpcodeEdit {
            target,
            code: format!(
                "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * {factor}\nxout aSig"
            ),
            comments: comments.into(),
        };
        let xml = resource.edited_xml_with_opcodes(fields, &[change]).unwrap();
        assert_eq!(
            read_resource_xml(&xml, &source).value.unwrap().save_xml(),
            xml
        );
        xml
    };
    let original = client.get_item_payload(&id).unwrap();
    let fields = [(ResourceFieldKey::Comments, "Library voice".into())];
    let combined = edit(&original.payload_xml, &fields, 3, "Third harmonic");
    let broken = combined.replace("</instrument>", "");
    assert!(matches!(
        client.update_item(&id, 1, "broken", &broken),
        Err(Error::Rejected(_))
    ));
    assert_eq!(client.get_snapshot().unwrap().content_revision, 1);
    assert_eq!(check_instrument(&mut client, 0, name, "nested synth"), id);

    let saved = client.update_item(&id, 1, name, &combined).unwrap();
    assert_eq!(saved, client.get_node(&id).unwrap());
    assert_eq!(client.get_snapshot().unwrap().content_revision, 2);
    assert_eq!(check_instrument(&mut client, 1, name, "nested synth"), id);
    let stored = client.get_item_payload(&id).unwrap();
    let private = edit(&stored.payload_xml, &[], 4, "Fourth harmonic");
    assert!(matches!(
        client.update_item(&id, 1, "stale", &private),
        Err(Error::Rejected(message)) if message == "Stale revision"
    ));
    assert_eq!(client.get_snapshot().unwrap().content_revision, 2);
    assert_eq!(client.get_item_payload(&id).unwrap(), stored);

    // Discard the response and reconcile by reopening, never by retrying the write.
    drop(client.update_item(&id, saved.revision, name, &private));
    client.close().unwrap();
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 3);
    assert_eq!(check_instrument(&mut client, 2, name, "nested synth"), id);
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn reopen_library_voice() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 4);
    check_instrument(&mut client, 3, "Nested Synth", "nested synth");
    client.close().unwrap();
}

fn library_synth(xml: &str) -> blue_data::project::Resource {
    use blue_data::project::{ResourceOrigin, ResourceSource, read_resource_xml};
    let source = ResourceSource {
        kind: ResourceKind::Instrument,
        origin: ResourceOrigin::Library,
        label: "Nested Synth".into(),
        id_prefix: "library".into(),
    };
    read_resource_xml(xml, &source).value.unwrap()
}

fn edit_knob(combined: bool) {
    use blue_data::project::ResourceOpcodeEdit;

    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 1);
    let name = "Nested Synth";
    let id = check_instrument(&mut client, 0, name, "nested synth");
    let original = client.get_item_payload(&id).unwrap();
    let voice = library_synth(&original.payload_xml);
    let freq = "library-instrument-3-2";
    let knob = voice.bsb_knob_edit(freq, 660.0).unwrap();
    let opcode = combined.then(|| ResourceOpcodeEdit {
        target: voice.bsb_opcodes().unwrap().remove(0),
        code: "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 2\nxout aSig".into(),
        comments: "Octave".into(),
    });
    let xml = voice
        .edited_xml_with_bsb(&[], opcode.as_slice(), &[knob])
        .unwrap();
    assert_eq!(xml, bsb(1, &id).payload_xml);
    let reloaded = library_synth(&xml);
    let unchanged = reloaded.bsb_knob_edit(freq, 660.0).unwrap();
    assert_eq!(
        reloaded
            .edited_xml_with_bsb(&[], &[], &[unchanged])
            .unwrap(),
        xml
    );

    let saved = client.update_item(&id, 1, name, &xml).unwrap();
    assert_eq!(saved.revision, 2);
    assert!(matches!(
        client.update_item(&id, 1, name, &original.payload_xml),
        Err(Error::Rejected(message)) if message == "Stale revision"
    ));
    assert_eq!(client.get_snapshot().unwrap().content_revision, 2);
    assert_eq!(check_instrument(&mut client, 1, name, "nested synth"), id);
    client.close().unwrap();
}

#[test]
#[ignore = "requires the live Electron peer"]
fn edit_library_knob() {
    edit_knob(false);
}

#[test]
#[ignore = "requires the live Electron peer"]
fn edit_library_knob_and_opcode() {
    edit_knob(true);
}

#[test]
#[ignore = "requires the live Electron peer"]
fn reopen_library_knob() {
    let (mut client, snapshot) = Client::open(&profile(), Arc::default()).unwrap();
    assert_eq!(snapshot.content_revision, 3);
    let id = check_instrument(&mut client, 2, "Nested Synth", "nested synth");
    let xml = client.get_item_payload(&id).unwrap().payload_xml;
    assert_eq!(library_synth(&xml).save_xml(), xml);
    client.close().unwrap();
}
