use blue_data::project::{
    EditError, MixerChannel, MixerEdit, MixerRoutingIssue, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn fixture(strips: &[(&str, &str)], bypassed: bool) -> String {
    let marker = r#"<channelList list="subChannels">"#;
    let (prefix, rest) = STUDY.split_once(marker).unwrap();
    let (_, suffix) = rest.split_once("</channelList>").unwrap();
    let mut result = format!("{prefix}{marker}");
    for &(strip, output) in strips {
        let send = match strip {
            "A" => Some(("B", "a-send", true, 0.5)),
            "B" => Some(("A", "b-send", !bypassed, 0.0)),
            _ => None,
        };
        let send = send.map_or_else(String::new, |(target, id, enabled, amount)| {
            format!(
                r#"<send><sendChannel>{target}</sendChannel><enabled>{enabled}</enabled><level>{amount}</level><parameter name="Send Amount" uniqueId="{id}"/></send>"#
            )
        });
        result.push_str(&format!(
            r#"<channel><name>{strip}</name><outChannel>{output}</outChannel><parameter name="Volume" label="dB" min="-96" max="12" uniqueId="{strip}-level"/><effectsChain bin="pre">{send}</effectsChain></channel>"#
        ));
    }
    result.push_str("</channelList>");
    result.push_str(suffix);
    result
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "mixer-ordering.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

fn strip(doc: &ProjectDocument, name: &str) -> MixerChannel {
    doc.mixer_snapshot()
        .channels
        .into_iter()
        .find(|strip| strip.name == name)
        .unwrap()
}

fn assert_playback_order(doc: &ProjectDocument, expected: &[&str]) {
    let playback = doc.to_realtime_playback_csd().unwrap();
    let gates = playback.mixer_gate_bindings.unwrap().gates;
    let rendered_returns: Vec<_> = gates
        .iter()
        .filter(|gate| gate.locator.channel_kind == "sub" && gate.locator.route == "output")
        .map(|gate| gate.locator.entry_identity.strip_prefix("output:").unwrap())
        .collect();
    assert_eq!(rendered_returns, expected);
    let send = gates
        .iter()
        .find(|gate| gate.locator.entry_identity == "send:a-send")
        .unwrap();
    assert_eq!(send.locator.channel_identity, "channel:sub:A-level");
    assert_eq!(send.locator.target_name.as_deref(), Some("B"));
    assert_eq!(send.initial, 1);
    assert!(
        !gates
            .iter()
            .any(|gate| gate.locator.entry_identity == "send:b-send")
    );
    let gain = format!(" * kMixGateState_{}", send.ordinal);
    assert!(
        playback
            .csd_text
            .lines()
            .zip(playback.csd_text.lines().skip(1))
            .any(|(line, next)| {
                line.trim_start().starts_with("kMixSendGain = ")
                    && line.ends_with(&gain)
                    && next.contains("ga_bluesub_B_0\t+=\tga_bluesub_A_0 * kMixSendGain")
            })
    );
}

#[test]
fn an_independent_output_change_preserves_generation_around_legacy_dormant_feedback() {
    let original = fixture(&[("C", "Master"), ("A", "Master"), ("B", "Master")], true);
    let mut doc = load(&original);
    let original_disk = doc.to_disk_csd().unwrap();
    assert_playback_order(&doc, &["A-level", "B-level", "C-level"]);
    let from = strip(&doc, "C");
    let to = strip(&doc, "B");
    assert!(
        from.output_choices
            .iter()
            .any(|choice| choice.id == to.id && choice.issue.is_none())
    );

    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetOutput {
                target: from.id,
                destination: to.id,
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(strip(&doc, "C").output, "B");
    assert_eq!(strip(&doc, "B").pre[0], to.pre[0]);
    assert!(!strip(&doc, "B").pre[0].enabled);
    let disk = doc.to_disk_csd().unwrap();
    let send = disk.find("ga_bluesub_B_0\t+=\t(ga_bluesub_A_0 * ").unwrap();
    let output = disk.find("ga_bluesub_B_0\t+=\tga_bluesub_C_0").unwrap();
    let after = disk
        .find("ga_bluesub_Master_0\t+=\tga_bluesub_B_0")
        .unwrap();
    assert!(send < after && output < after);
    assert_playback_order(&doc, &["A-level", "C-level", "B-level"]);
    let current = doc.project().unwrap().save_xml();
    let reloaded = load(&current);
    assert_eq!(reloaded.to_disk_csd().unwrap(), disk);
    assert_playback_order(&reloaded, &["A-level", "C-level", "B-level"]);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), original_disk);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), disk);
}

#[test]
fn removing_a_return_can_no_longer_put_an_existing_send_backwards() {
    let original = fixture(&[("C", "A"), ("B", "Master"), ("A", "Master")], true);
    let mut doc = load(&original);
    let original_disk = doc.to_disk_csd().unwrap();
    assert_playback_order(&doc, &["C-level", "A-level", "B-level"]);

    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::RemoveSubchannel {
                target: strip(&doc, "C").id,
            },
        )))
        .unwrap()
        .unwrap();
    let disk = doc.to_disk_csd().unwrap();
    assert!(disk.contains("ga_bluesub_B_0\t+=\t(ga_bluesub_A_0 * "));
    assert!(!disk.contains("ga_bluesub_C_0"));
    assert_playback_order(&doc, &["A-level", "B-level"]);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), original_disk);
}

#[test]
fn emitted_feedback_and_proposed_dormant_feedback_still_fail() {
    let strips = [("C", "Master"), ("A", "Master"), ("B", "Master")];
    let active = load(&fixture(&strips, false));
    assert!(
        active
            .to_disk_csd()
            .unwrap_err()
            .message
            .contains("backwards send")
    );
    assert!(active.to_realtime_playback_csd().is_err());

    let mut dormant = load(&fixture(&strips, true));
    let a = strip(&dormant, "A");
    let b = strip(&dormant, "B");
    let before = dormant.history_state();
    assert_eq!(
        dormant
            .submit(ProjectOperation::Mixer(dormant.mixer_patch(
                MixerEdit::SetOutput {
                    target: b.id,
                    destination: a.id,
                }
            )))
            .unwrap_err(),
        EditError::MixerRouting(MixerRoutingIssue::Feedback)
    );
    assert_eq!(dormant.history_state(), before);
    assert!(dormant.to_disk_csd().is_ok());
}
