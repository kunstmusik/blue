//! Native half of rust/parity/library-interop.mjs. Ordinary Cargo tests need no Node installation.
#![cfg(feature = "unified-library")]

use blue_host::libraries::{Client, Error, ItemPayload, LibraryType, Profile, RecoveryAction};
use std::{
    env, fs,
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
    assert_eq!(payload, bsb(index, &node.id));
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
