//! One Master Pre owner, two staged controls and one adoption fence.
use super::*;
use blue_data::project::{BsbEdit, EffectEdit, MixerEdit, MixerTap, ProjectDocument};

const EXACT: &str = "routing-gain-selector-exact";
pub(super) const LOST_SCOPE: &str = "routing-gain-selector-lost-scope";
pub(super) const DECLINE: &str = "routing-gain-selector-decline";

pub(super) fn active(mode: &str) -> bool {
    matches!(mode, EXACT | LOST_SCOPE | DECLINE)
}

fn name(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
    bytes.extend_from_slice(value.as_bytes());
}

pub(super) fn prepare(request: u64, body: &[u8]) {
    let (rows, definitions) = body.split_at(1026);
    assert_eq!(rows, warm_rows(2));
    if request == 1 {
        let mut initial = 1_u16.to_le_bytes().to_vec();
        name(&mut initial, "gk_blueRustMixerGain_0");
        initial.extend_from_slice(&0.25_f64.to_le_bytes());
        initial.extend_from_slice(&1_u16.to_le_bytes());
        name(&mut initial, "gS_blueRustMixerGain_0");
        name(&mut initial, "old.wav");
        assert!(definitions.ends_with(&initial));
    } else {
        assert!(definitions.is_empty());
    }
}

pub(super) fn check_write(kind: u8, body: &[u8], amount: f64) {
    let mut expected = 0_u16.to_le_bytes().to_vec();
    if kind == 0x46 {
        name(&mut expected, "gk_blueRustMixerGain_0");
        expected.extend_from_slice(&amount.to_le_bytes());
    } else {
        name(&mut expected, "gS_blueRustMixerGain_0");
        name(&mut expected, "new.wav");
    }
    assert_eq!(body, expected);
}

fn paste_selector(doc: &mut ProjectDocument) -> String {
    let mut study = ProjectDocument::default();
    let xml = include_str!("../../../../../../../fixtures/live-selector.blue");
    assert!(study.load_xml(xml, "selector.blue", "donor").ok);
    let source = study.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone();
    let transfer = study.copy_effect(&source).unwrap();
    let paste = MixerEdit::PasteEffect {
        channel: doc.mixer_snapshot().channels.pop().unwrap().id,
        tap: MixerTap::Pre,
        after: None,
        effect: doc.detached_effect_transfer(&transfer.xml()).unwrap(),
    };
    capacity::edit(doc, paste);
    doc.mixer_snapshot().channels.pop().unwrap().pre[0]
        .id
        .clone()
}

#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn paired_selector_and_gain_recover_only_from_scoped_status_without_repeating_writes() {
    for mode in [EXACT, LOST_SCOPE, DECLINE] {
        let private = Private::new().unwrap();
        let (config, trace) = scripted(&private, mode);
        let (mut doc, startup, mut run) = cold_session(config);
        let target = paste_selector(&mut doc);
        let publish = |run: &mut EngineSession, doc: &ProjectDocument| {
            run.publish_current_routing_and_effect(
                doc.live_mixer_routing_update(&startup).unwrap(),
                Arc::new(AtomicU32::new(doc.revision())),
            )
        };
        assert_eq!(
            publish(&mut run, &doc).unwrap().unwrap().audible_revision,
            1
        );
        let prior = run.confirmed_manual_gain().unwrap();
        assert_eq!(prior.amount(), 0.25);
        let widgets = doc.effect_snapshot(&target).unwrap().interface.widgets;
        let change = capacity::edit(
            &mut doc,
            MixerEdit::EditEffect {
                target,
                edits: vec![
                    EffectEdit::Widget {
                        edit: BsbEdit::SetText {
                            widget: widgets[2].id.clone(),
                            value: "new.wav".into(),
                        },
                    },
                    EffectEdit::Widget {
                        edit: BsbEdit::SetValue {
                            widget: widgets[1].id.clone(),
                            value: 0.75,
                        },
                    },
                ],
            },
        );
        let mut expected = vec![0x48, 0x49];
        if mode == DECLINE {
            assert!(matches!(
                publish(&mut run, &doc),
                Err(DeliveryError::Rejected(_))
            ));
            let retained = run.confirmed_manual_gain().unwrap();
            assert!(Arc::ptr_eq(&retained.0, &prior.0));
            let redo = doc.replay(&change.inverse).unwrap();
            assert!(publish(&mut run, &doc).unwrap().is_none());
            doc.replay(&redo.inverse).unwrap();
            expected.extend([0x48, 0x46, 0x45, 0x4a]);
        }
        let result = publish(&mut run, &doc);
        if mode == LOST_SCOPE {
            assert!(matches!(
                result,
                Err(DeliveryError::Unresolved(EngineError::Protocol(_)))
            ));
            assert!(run.confirmed_manual_gains().is_empty());
            assert!(run.write_manual_gain(&prior, 0.5).is_err());
        } else {
            let applied = result.unwrap().unwrap();
            assert_eq!(
                (
                    applied.revision,
                    applied.audible_revision,
                    applied.sample_frame
                ),
                (doc.revision(), 2, 128)
            );
            let current = run.confirmed_manual_gain().unwrap();
            assert_eq!(current.owner(), prior.owner());
            assert_eq!(current.binding(), prior.binding());
            assert_eq!(current.amount(), 0.75);
            assert!(matches!(
                run.write_manual_gain(&prior, 0.5),
                Err(DeliveryError::Fenced)
            ));
            assert!(matches!(
                publish(&mut run, &doc),
                Err(DeliveryError::InvalidInput(_))
            ));
            run.write_manual_gain(&current, 0.5).unwrap();
            assert_eq!(run.confirmed_manual_gain().unwrap().amount(), 0.75);
            run.stop().unwrap();
        }
        assert_reaped(&trace);
        expected.extend([0x48, 0x46, 0x45, 0x49, 0x47]);
        if mode != LOST_SCOPE {
            expected.push(0x46); // Fresh preview only, after the snapshot.
        }
        let codes = fs::read(trace).unwrap();
        fs::remove_dir_all(&private.dir).unwrap();
        let sent: Vec<_> = codes
            .into_iter()
            .skip_while(|code| *code != 0x48)
            .filter(|code| (0x45..=0x4c).contains(code))
            .collect();
        assert_eq!(sent, expected, "{mode}");
    }
}
