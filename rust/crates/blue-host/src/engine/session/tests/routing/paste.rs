//! Ordinary Score. A copied delay, Send and trim share one prepare and receipt.
use super::*;
use blue_data::project::{
    LiveMixerRoutingStartup, MixerEdit, MixerEntryTransfer, MixerTap, ProjectDocument,
};
use capacity::{edit, publish, start_session};

const PRE: &str = "routing-paste-pre";
const POST: &str = "routing-paste-post";
const PARTIAL: &str = "routing-paste-partial";
pub(super) const STALE: &str = "routing-paste-stale";
pub(super) const FAILED: &str = "routing-paste-failed";
pub(super) const CANCELLED: &str = "routing-paste-cancelled";

pub(super) const UNSUPPORTED: &str = "routing-paste-unsupported";
const INSTALL_FAILED: &str = "routing-paste-install-failed";

pub(super) fn single_refusal(mode: &str) -> bool {
    matches!(mode, UNSUPPORTED | INSTALL_FAILED)
}

fn tap(mode: &str) -> MixerTap {
    if mode == PRE {
        MixerTap::Pre
    } else {
        MixerTap::Post
    }
}

fn study(mode: &str) -> (ProjectDocument, LiveMixerRoutingStartup) {
    let fixture = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/live-delay.blue"
    ));
    let (start, tail) = fixture.rsplit_once("<effect>").unwrap();
    let (_, end) = tail.split_once("</effect>").unwrap();
    let xml = format!("{start}{end}")
        .replace("<ksmps>64", "<ksmps>32")
        .replace("<mixer>", r#"<mixer panningEnabled="false">"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "paste.blue", "setup").ok);
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let tap = tap(mode);
    edit(
        &mut doc,
        MixerEdit::MoveEntryTo {
            target: master.post[1].id.clone(),
            channel: source.id.clone(),
            tap,
            index: 0,
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap,
            destination: room.id,
        },
    );
    let mut saved = ProjectDocument::default();
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    assert!(saved.load_xml(&xml, "paste.blue", "host-test").ok);
    let startup = saved
        .prepare_cold_mixer_routing(&saved.to_realtime_engine_plan().unwrap())
        .unwrap();
    (saved, startup)
}

pub(super) fn image(mode: &str, audible: u64) -> LiveMixerRoutingGraph {
    static START: std::sync::OnceLock<LiveMixerRoutingGraph> = std::sync::OnceLock::new();
    let mut graph = START.get_or_init(|| study(mode).1.graph).clone();
    if !single_refusal(mode) && (audible == 1 || audible == 3) {
        graph.sends.insert(
            0,
            LiveMixerRouteSend {
                token: 1025,
                incarnation: if audible == 1 { 2 } else { 3 },
                ..graph.sends[0]
            },
        );
    }
    graph
}

fn rows(mode: &str, source: &[u16]) -> Vec<u8> {
    let mut rows = vec![0_u16; 512];
    rows[5] = 1;
    rows.insert(6, 1); // Uninterrupted Master delay.
    let site = usize::from(mode != PRE);
    rows[site] = source.len() as u16;
    rows.splice(site + 1..site + 1, source.iter().copied());
    rows.into_iter().flat_map(u16::to_le_bytes).collect()
}

pub(super) fn snapshot_rows(mode: &str, audible: u64) -> Vec<u8> {
    if audible == 0 {
        return rows(mode, &[0, 1024]);
    }
    // All tokens are present. A misplaced trim still changes what the Send hears.
    if mode == PARTIAL {
        rows(mode, &[0, 2, 3, 1025, 1024])
    } else {
        rows(mode, &[0, 2, 1025, 3, 1024])
    }
}

pub(super) fn check_request(mode: &str, request: u64, bytes: &[u8]) {
    if single_refusal(mode) {
        // An explicit new request consumes a fresh processor token.
        let slot = match request {
            1 => 2,
            2 => 3,
            _ => panic!("unexpected processor retry {request}"),
        };
        let expected = rows(mode, &[0, slot, 1024]);
        let (actual, definitions) = bytes.split_at(expected.len());
        assert_eq!(actual, expected);
        assert_eq!(&definitions[..4], &[1, slot as u8, 0, 1]);
        return;
    }
    if request == 2 && !matches!(mode, FAILED | CANCELLED) {
        assert_eq!(bytes, rows(mode, &[0, 1024]));
        return;
    }
    // A refused attempt consumes both logical processor tokens.
    let slot = if request == 1 { 2 } else { 4 };
    let expected = rows(mode, &[0, slot, 1025, slot + 1, 1024]);
    let (actual, mut defs) = bytes.split_at(expected.len());
    assert_eq!(actual, expected);
    assert_eq!(defs[0], 2);
    defs = &defs[1..];
    for token in [slot, slot + 1] {
        assert_eq!(&defs[..3], &[token as u8, 0, 1]);
        let name = usize::from(u16::from_le_bytes(defs[3..5].try_into().unwrap()));
        let source = &defs[5 + name..];
        let len = u32::from_le_bytes(source[..4].try_into().unwrap()) as usize;
        assert!(len > 0);
        assert_eq!(&source[4 + len..8 + len], &[0; 4]); // No private controls.
        defs = &source[8 + len..];
    }
    assert!(defs.is_empty());
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn mixed_paste_uses_one_receipt_and_never_retries_a_partial_group() {
    let private = Private::new().unwrap();
    for mode in [PRE, POST, PARTIAL, STALE, FAILED, CANCELLED] {
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup) = study(mode);
        let mut run = start_session(config, &doc, &startup);
        let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let tap = tap(mode);
        let chain = if mode == PRE { source.pre } else { source.post };
        let entries = vec![
            MixerEntryTransfer::Effect {
                effect: doc.copy_effect(&master.post[0].id).unwrap(),
            },
            MixerEntryTransfer::Send {
                send: doc.copy_send(&chain[1].id).unwrap(),
            },
            MixerEntryTransfer::Effect {
                effect: doc.copy_effect(&chain[0].id).unwrap(),
            },
        ];
        let paste = edit(
            &mut doc,
            MixerEdit::PasteChainEntries {
                channel: source.id,
                tap,
                after: Some(chain[0].id.clone()),
                entries,
            },
        );
        let pasted = doc.mixer_snapshot().channels.remove(0);
        let copy = if mode == PRE {
            &pasted.pre[2]
        } else {
            &pasted.post[2]
        };
        let controls = run.confirmed_dynamic_routes().unwrap();
        let original = controls[0].target();
        assert_eq!(original.owner, chain[1].id);
        let requests = || {
            fs::read(&trace)
                .unwrap()
                .into_iter()
                .filter(|b| (0x47..=0x4c).contains(b))
                .collect::<Vec<_>>()
        };
        let result = publish(&mut run, &doc, &startup);
        let mut expected = vec![0x47, 0x48];
        if mode != FAILED {
            expected.push(0x49);
        }
        let refused = matches!(mode, FAILED | CANCELLED);
        if !refused {
            expected.push(0x47);
        }
        assert_eq!(requests(), expected, "{mode}");
        if matches!(mode, PARTIAL | STALE) {
            assert!(matches!(
                result,
                Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
            ));
            drop(run);
            assert_reaped(&trace);
            continue;
        }
        if refused {
            assert!(matches!(
                (mode, result),
                (FAILED, Err(DeliveryError::Rejected(_))) | (CANCELLED, Err(DeliveryError::Fenced))
            ));
            assert!(matches!(
                publish(&mut run, &doc, &startup),
                Err(DeliveryError::InvalidInput(_))
            ));
        } else {
            let proof = result.unwrap().unwrap();
            assert_eq!(
                (proof.revision, proof.audible_revision, proof.retained_rack),
                (doc.revision(), 1, false)
            );
            let active = run.confirmed_dynamic_routes().unwrap();
            assert_eq!(active.len(), 2);
            assert_eq!(active[0].target().owner, copy.id);
            assert_eq!(active[0].target().incarnation, 2);
            assert_eq!(active[1].target(), original);
        }
        let redo = doc.replay(&paste.inverse).unwrap();
        let undo = publish(&mut run, &doc, &startup).unwrap();
        if refused {
            assert!(undo.is_none());
        } else {
            assert_eq!(undo.unwrap().audible_revision, 2);
            expected.extend([0x48, 0x49]);
        }
        assert_eq!(requests(), expected);
        let active = run.confirmed_dynamic_routes().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].target(), original);
        doc.replay(&redo.inverse).unwrap();
        let proof = publish(&mut run, &doc, &startup).unwrap().unwrap();
        assert_eq!(proof.audible_revision, if refused { 1 } else { 3 });
        let active = run.confirmed_dynamic_routes().unwrap();
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].target().owner, copy.id);
        assert_eq!(active[0].target().incarnation, if refused { 2 } else { 3 });
        assert_eq!(active[1].target(), original);
        expected.extend([0x48, 0x49]);
        assert_eq!(requests(), expected);
        run.stop().unwrap();
        assert_reaped(&trace);
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

// The scripted peer refuses a model-qualified descriptor. This boundary
// does not infer compiler versus initializer provenance from diagnostic text.
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn a_refused_anchor_cannot_travel_with_a_dependent_move_or_a_disjoint_paste() {
    let private = Private::new().unwrap();
    for mode in [UNSUPPORTED, INSTALL_FAILED] {
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup) = study(mode);
        let mut run = start_session(config, &doc, &startup);
        let [source, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        let controls = run.confirmed_dynamic_routes().unwrap();
        assert_eq!(controls.len(), 1);
        let send = controls[0].target();
        assert_eq!(send.owner, source.post[1].id);
        let writes = || {
            let trace = fs::read(&trace).unwrap();
            trace
                .into_iter()
                .filter(|b| (0x48..=0x4c).contains(b))
                .collect::<Vec<_>>()
        };
        let check_send = |run: &mut EngineSession| {
            let confirmed = run.confirmed_dynamic_routes().unwrap();
            assert_eq!(confirmed.len(), 1);
            assert_eq!(confirmed[0].target(), send);
        };
        let blocked = |run: &mut EngineSession, doc: &ProjectDocument| {
            let result = publish(run, doc, &startup);
            assert!(
                matches!(&result, Err(DeliveryError::Rejected(_))),
                "{mode}: {result:?}"
            );
            check_send(run);
            assert_eq!(writes(), [0x48], "{mode}");
        };
        let effect = doc.copy_effect(&master.post[0].id).unwrap();
        let paste = edit(
            &mut doc,
            MixerEdit::PasteEffect {
                channel: source.id.clone(),
                tap: MixerTap::Post,
                after: Some(source.post[0].id.clone()),
                effect,
            },
        );
        // The refusal must be the first actual submission, not a local
        // exclusion followed by a retry on the next placement.
        blocked(&mut run, &doc);
        let movement = edit(
            &mut doc,
            MixerEdit::MoveEntryTo {
                target: master.post[0].id.clone(),
                channel: source.id.clone(),
                tap: MixerTap::Post,
                index: 1,
            },
        );
        blocked(&mut run, &doc);
        doc.replay(&movement.inverse).unwrap();
        blocked(&mut run, &doc);
        // Offer the disjoint paste without the movement. Rejecting the
        // move alone must not be sufficient to pass this case.
        let effect = doc.copy_effect(&source.post[0].id).unwrap();
        let sibling = edit(
            &mut doc,
            MixerEdit::PasteEffect {
                channel: master.id.clone(),
                tap: MixerTap::Pre,
                after: None,
                effect,
            },
        );
        blocked(&mut run, &doc);
        // Each Undo still contains the failed descriptor until the anchor
        // itself is gone. The confirmed graph requires no native write.
        doc.replay(&sibling.inverse).unwrap();
        blocked(&mut run, &doc);
        doc.replay(&paste.inverse).unwrap();
        assert!(publish(&mut run, &doc, &startup).unwrap().is_none());
        assert_eq!(writes(), [0x48], "{mode}");
        check_send(&mut run);
        let effect = doc.copy_effect(&master.post[0].id).unwrap();
        edit(
            &mut doc,
            MixerEdit::PasteEffect {
                channel: source.id,
                tap: MixerTap::Post,
                after: Some(source.post[0].id.clone()),
                effect,
            },
        );
        let proof = publish(&mut run, &doc, &startup).unwrap().unwrap();
        assert_eq!(
            (proof.revision, proof.audible_revision),
            (doc.revision(), 1)
        );
        assert_eq!(writes(), [0x48, 0x48, 0x49], "{mode}");
        check_send(&mut run);
        run.stop().unwrap();
        assert_reaped(&trace);
    }
    fs::remove_dir_all(&private.dir).unwrap();
}
