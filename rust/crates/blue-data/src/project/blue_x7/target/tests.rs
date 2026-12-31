//! Check the boundaries used by the inliner against the attributed crate
//! asset. The independent provenance test checks the module bytes.
use super::{BlueX7, MODULE};
use crate::project::BlueX7Edit;

const ADAPT: &str = "  ; live active-note adaptation (kLiveDirty == 1)";
const RELEASE: &str = "  kRel = release:k()";
const DISPATCH: &str = "aOut = dx7_render_algorithm(iAlgo, kGain, kDph, iPh0A, kFbAmt)";

fn unique(text: &str, marker: &str) -> usize {
    assert_eq!(
        text.matches(marker).count(),
        1,
        "expected exactly one {marker}"
    );
    text.find(marker).unwrap()
}

// Match an entire statement. A commented example or a trailing arithmetic
// operation must not stand in for the intended assignment.
fn statement(text: &str, expected: &str) {
    let count = text
        .lines()
        .filter(|line| line.split_once(';').map_or(*line, |(code, _)| code).trim() == expected)
        .count();
    assert_eq!(count, 1, "expected one executable {expected}");
}

fn check_controls(initial: &str, live: &str, base: usize) {
    statement(initial, "iBlueX7GateSeconds = abs(p3)");
    statement(
        initial,
        &format!("iBlueX7Voice[134] = i(gk_blue_auto{base}) - 1"),
    );
    statement(live, "if kBlueX7Dirty == 1 then");
    let feedback = base + 1;
    statement(
        live,
        &format!("kFbAmt = (gk_blue_auto{feedback} == 0 ? 0 : 2 ^ (gk_blue_auto{feedback} - 8))"),
    );
    statement(live, &format!("kPmd = gk_blue_auto{}", base + 6));
    statement(
        live,
        &format!(
            "kAmdPeak = 52.75 * (exp(0.0429 * gk_blue_auto{}) - 1) / (exp(0.0429 * 99) - 1)",
            base + 7
        ),
    );

    // Explicit descriptor offsets and reverse-ordered voice slots, independent
    // of the generator's operator stride and mask calculations.
    let mut initial_bits = Vec::new();
    let mut live_bits = Vec::new();
    for (i, (slot, output, enabled, bit)) in [
        (121, 35_usize, 40_usize, 1),
        (100, 57, 62, 2),
        (79, 79, 84, 4),
        (58, 101, 106, 8),
        (37, 123, 128, 16),
        (16, 145, 150, 32),
    ]
    .into_iter()
    .enumerate()
    {
        statement(
            initial,
            &format!("kBlueX7LiveOutputLevelSeen[{i}] = iBlueX7Voice[{slot}]"),
        );
        statement(
            initial,
            &format!("iBlueX7Voice[{slot}] = i(gk_blue_auto{})", base + output),
        );
        statement(
            live,
            &format!("kBlueX7Op{}NewOl = gk_blue_auto{}", i + 1, base + output),
        );
        statement(
            live,
            &format!("kEnabled[{i}] = int(kBlueX7LiveMaskLocal / (2 ^ {i})) % 2"),
        );
        let symbol = format!("gk_blue_auto{}", base + enabled);
        initial_bits.push(format!("(i({symbol}) > 0 ? {bit} : 0)"));
        live_bits.push(format!("({symbol} > 0 ? {bit} : 0)"));
    }
    statement(
        initial,
        &format!("iBlueX7OperatorMask = {}", initial_bits.join(" + ")),
    );
    statement(
        live,
        &format!("kBlueX7LiveMaskLocal = {}", live_bits.join(" + ")),
    );
}

#[test]
fn embedded_voice_has_the_ordered_signature_and_substitution_sites() {
    let start = unique(MODULE, "opcode bluex7_voice(");
    let (signature, body) = MODULE[start..].split_once('\n').unwrap();
    assert_eq!(
        signature,
        "opcode bluex7_voice(iMidiNote, iVelocity, iVoice[], iOperatorMask, iGateSeconds, kLiveVoice[], kLiveMask, kLiveDirty):a"
    );
    let (body, _) = body.split_once("\nendop").unwrap();
    statement(body, RELEASE.trim());
    statement(body, DISPATCH);
    statement(body, "xout aOut");
    let adapt = unique(body, ADAPT);
    let release = unique(body, RELEASE);
    let dispatch = unique(body, DISPATCH);
    let output = unique(body, "xout aOut");
    assert!(adapt < release && release < dispatch);
    assert_eq!(body[output..].trim_end(), "xout aOut");
    let head = &body[..adapt];
    for (parameter, reads) in [
        ("iMidiNote", 1),
        ("iVelocity", 2),
        ("iVoice[", 29),
        ("iOperatorMask", 1),
        ("iGateSeconds", 1),
        ("kLiveVoice", 0),
    ] {
        assert_eq!(head.matches(parameter).count(), reads, "{parameter}");
    }
    let replaced = &body[adapt..release];
    assert_eq!(replaced.matches("kLiveVoice[").count(), 27);
    assert_eq!(replaced.matches("kLiveMask").count(), 1);
    let retained = &body[release..dispatch];
    assert_eq!(retained.matches("kLiveVoice[").count(), 2);
    for region in [replaced, retained] {
        let level = unique(region, "kPegLvlT[kLiveVoice[130 + kPegIx]]");
        let rate = unique(region, "kPegRateT[kLiveVoice[126 + kPegIx]]");
        assert!(level < rate);
    }
}

#[test]
fn embedded_voice_specializes_the_selected_algorithm_and_preserves_post_code() {
    // Include identifiers subject to replacement, outside the embedded body.
    const POST: &str = "; iVoice iVelocity kLiveVoice kLiveDirty xout aOut\nout aout";
    for (algorithm, base) in [(1, 0), (19, 17), (32, 201)] {
        let mut voice = BlueX7::default_voice();
        if let Some(mut change) = voice
            .prepare_edit(&BlueX7Edit::SetControl {
                key: "common.algorithm".into(),
                value: algorithm,
            })
            .unwrap()
        {
            change.swap(&mut voice);
        }
        voice.post = POST.to_owned();
        let generated = voice.instrument(base);
        let body = generated.strip_suffix(&format!("\n{POST}\n")).unwrap();
        for stale in [
            "kLiveVoice",
            "kLiveMask",
            "kLiveDirty",
            "iMidiNote",
            "iVelocity",
            "iVoice",
            "iOperatorMask",
            "iGateSeconds",
            "xout",
            "endop",
        ] {
            assert!(!body.contains(stale), "unadapted {stale}");
        }
        let start = unique(body, "  iNote = iBlueX7MidiNote");
        let live = unique(body, "  ; generated scalar live adaptation");
        let release = unique(body, RELEASE);
        check_controls(&body[..start], &body[live..release], base);
        statement(body, RELEASE.trim());
        statement(body, "aout = aOut");
        let head = &body[start..live];
        assert_eq!(head.matches("iBlueX7Voice[").count(), 29);
        assert_eq!(head.matches("i(p5)").count(), 2);
        unique(head, "int(iBlueX7OperatorMask)");
        unique(head, "abs(iBlueX7GateSeconds)");
        for (name, offset) in [("Rate", 126), ("Level", 130)] {
            for stage in 0..4 {
                statement(
                    &body[..start],
                    &format!(
                        "kBlueX7LivePeg{name}[{stage}] = iBlueX7Voice[{}]",
                        offset + stage
                    ),
                );
            }
        }
        let level = unique(body, "kPegLvlT[kBlueX7LivePegLevel[kPegIx]]");
        let rate = unique(body, "kPegRateT[kBlueX7LivePegRate[kPegIx]]");
        let selected = format!(
            "if iAlgo == {} then\n      aOut = dx7_algo_{algorithm:02}(kGain, kDph, iPh0A, kFbAmt)\n    else\n      {DISPATCH}\n    endif",
            algorithm - 1
        );
        let branch = unique(body, &selected);
        let voice = MODULE
            .split_once("opcode bluex7_voice(")
            .unwrap()
            .1
            .split_once("\nendop")
            .unwrap()
            .0;
        let expected = voice[unique(voice, RELEASE)..]
            .replace("kLiveVoice[130 + kPegIx]", "kBlueX7LivePegLevel[kPegIx]")
            .replace("kLiveVoice[126 + kPegIx]", "kBlueX7LivePegRate[kPegIx]")
            .replace(DISPATCH, &selected)
            .replace("xout aOut", "aout = aOut");
        assert_eq!(&body[release..], expected);
        unique(body, DISPATCH);
        unique(body, "dx7_algo_");
        assert!(release < level && level < rate && rate < branch);
        assert!(branch < unique(body, "aout = aOut"));
        assert!(body.ends_with("aout = aOut"));
    }
}
