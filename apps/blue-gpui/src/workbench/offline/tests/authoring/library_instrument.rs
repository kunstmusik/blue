use super::super::{two_tone_disk_score, verify_two_tone_disk_wave};
use super::{click, drive, render, wait_for_render_worker, wait_until, welcome, workbench};
use crate::{
    test_support::{self, stereo_pcm16},
    workbench::library_transfer::{self, Transfer},
};
use blue_data::project::{BsbInterface, BsbKind, BsbWidget};
use blue_host::libraries::{Client, LibraryType, Profile, SupportStatus};
use gpui_kit::{
    self as gpui, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

const LIBRARY_LABEL: &str = "Transfer test item";
const INSTRUMENT_NAME: &str = "Library Test Tone";
const BODY: &str = "aLibraryTone poscil 0.12, p4\nouts aLibraryTone, aLibraryTone";

const BSB_LIBRARY_LABEL: &str = "Structured BSB Study";
const BSB_INSTRUMENT_NAME: &str = "Nested Synth";
const VOICE_TONE_ORIGINAL: &str =
    "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult\nxout aSig";
const VOICE_TONE_EDITED: &str =
    "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 2\nxout aSig";
const BSB_LIBRARY_SOURCE_IDS: [&str; 7] = [
    "lib-outer-group",
    "lib-inner-group",
    "lib-freq-knob",
    "lib-mult-dd",
    "lib-amp-knob",
    "lib-param-freq",
    "lib-param-amp",
];

fn bsb_library_payload() -> String {
    format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
  <name>{BSB_INSTRUMENT_NAME}</name>
  <instrumentText>aTone VoiceTone &lt;freq&gt;, &lt;mult&gt;, &lt;amp&gt;
outs aTone, aTone</instrumentText>
  <opcodeList>
    <udo>
      <style>CLASSIC</style>
      <opcodeName>VoiceTone</opcodeName>
      <outTypes>a</outTypes>
      <inTypes>kik</inTypes>
      <codeBody>{VOICE_TONE_ORIGINAL}</codeBody>
      <comments>Local voice oscillator</comments>
    </udo>
  </opcodeList>
  <graphicInterface editEnabled="false">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
      <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-outer-group">
        <x>8</x><y>8</y>
        <groupName>Voice</groupName><width>260</width><height>160</height>
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="lib-inner-group">
          <x>8</x><y>8</y>
          <groupName>Controls</groupName><width>240</width><height>140</height>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="lib-freq-knob" version="2">
            <objectName>freq</objectName><x>10</x><y>10</y>
            <minimum>200</minimum><maximum>1000</maximum><value>440</value>
            <label>Freq</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>
            <valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>
          </bsbObject>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="lib-mult-dd" version="2">
            <objectName>mult</objectName><x>80</x><y>10</y>
            <selectedIndex>0</selectedIndex><automationAllowed>false</automationAllowed>
            <bsbDropdownItemList>
              <bsbDropdownItem uniqueId="opt-unison"><name>Unison</name><value>1</value></bsbDropdownItem>
              <bsbDropdownItem uniqueId="opt-fifth"><name>Fifth</name><value>1.5</value></bsbDropdownItem>
            </bsbDropdownItemList>
          </bsbObject>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="lib-amp-knob" version="2">
            <objectName>amp</objectName><x>160</x><y>10</y>
            <minimum>0</minimum><maximum>0.5</maximum><value>0.12</value>
            <label>Amp</label><labelEnabled>true</labelEnabled><knobWidth>60</knobWidth>
            <valueDisplayEnabled>true</valueDisplayEnabled><automationAllowed>true</automationAllowed>
          </bsbObject>
        </bsbObject>
      </bsbObject>
    </bsbObject>
  </graphicInterface>
  <parameterList>
    <parameter uniqueId="lib-param-freq" name="freq" min="200" max="1000" value="440" bdresolution="-1" automationEnabled="false"/>
    <parameter uniqueId="lib-param-amp" name="amp" min="0" max="0.5" value="0.12" bdresolution="-1" automationEnabled="false"/>
  </parameterList>
  <presetGroup name="Presets">
    <presetGroup name="Tones">
      <preset name="Base" uniqueId="preset-base">
        <setting name="freq">ver2:440</setting>
        <setting name="mult">id:opt-unison</setting>
        <setting name="amp">ver2:0.12</setting>
      </preset>
      <preset name="High" uniqueId="preset-high">
        <setting name="freq">ver2:300</setting>
        <setting name="mult">id:opt-fifth</setting>
        <setting name="amp">ver2:0.16</setting>
      </preset>
    </presetGroup>
  </presetGroup>
</instrument>"#
    )
}

fn bsb_project_xml() -> String {
    two_tone_disk_score()
        .replace("ifreq = p4", "ifreq = 220")
        .replace(
            "i1 0.25 0.5 440 0.2\ni1 1 0.5 660 0.2",
            "i2 0.25 0.5\ni3 1 0.5",
        )
}

fn extract_csd_block<'a>(csd: &'a str, start_prefix: &str, end_marker: &str) -> &'a str {
    let start = csd
        .find(start_prefix)
        .unwrap_or_else(|| panic!("missing block starting with {start_prefix:?} in:\n{csd}"));
    let rest = &csd[start..];
    let end = rest
        .find(end_marker)
        .unwrap_or_else(|| panic!("missing end marker {end_marker:?} after {start_prefix:?}"));
    &rest[..end + end_marker.len()]
}

fn assert_two_copy_bsb_csd(csd: &str) {
    let mut inits = std::collections::HashMap::new();
    for line in csd.lines().map(str::trim) {
        if let Some((var, val)) = line.split_once(" init ")
            && var.starts_with("gk_blue_auto")
        {
            assert!(
                inits.insert(var.trim(), val.trim()).is_none(),
                "duplicate init {var}"
            );
        }
    }
    let udo1 = extract_csd_block(csd, "opcode VoiceTone,a,kik", "endop");
    let udo2 = extract_csd_block(csd, "opcode uniqueUDO0,a,kik", "endop");
    assert!(udo1.contains("kFreq * iMult * 2"), "{udo1}");
    assert!(udo2.contains("poscil kAmp, kFreq * iMult\n"), "{udo2}");
    assert!(!udo2.contains("kFreq * iMult * 2"), "{udo2}");

    let instr2 = extract_csd_block(csd, &format!("instr 2\t;{BSB_INSTRUMENT_NAME}"), "endin");
    let instr3 = extract_csd_block(csd, &format!("instr 3\t;{BSB_INSTRUMENT_NAME}"), "endin");
    let check_call = |block: &str, opcode: &str, mult: &str, freq: &str, amp: &str| {
        let line = block
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(&format!("aTone {opcode} ")))
            .unwrap_or_else(|| panic!("missing call to {opcode} in:\n{block}"));
        let args: Vec<&str> = line
            .strip_prefix(&format!("aTone {opcode} "))
            .unwrap()
            .split(',')
            .map(str::trim)
            .collect();
        assert_eq!(args.len(), 3, "unexpected args in {line}");
        assert_eq!(inits.get(args[0]).copied(), Some(freq), "freq arg {line}");
        assert_eq!(args[1], mult, "mult arg {line}");
        assert_eq!(inits.get(args[2]).copied(), Some(amp), "amp arg {line}");
        assert_ne!(args[0], args[2]);
    };
    check_call(instr2, "VoiceTone", "1.5", "300", "0.16");
    check_call(instr3, "uniqueUDO0", "1", "440", "0.12");
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BsbIdentity {
    outer_group: String,
    inner_group: String,
    freq_widget: String,
    freq_param: String,
    mult_widget: String,
    amp_widget: String,
    amp_param: String,
}

impl BsbIdentity {
    fn persistent_ids(&self) -> [&str; 7] {
        [
            self.outer_group.as_str(),
            self.inner_group.as_str(),
            self.freq_widget.as_str(),
            self.freq_param.as_str(),
            self.mult_widget.as_str(),
            self.amp_widget.as_str(),
            self.amp_param.as_str(),
        ]
    }
}

fn bsb_controls(interface: &BsbInterface) -> (BsbIdentity, f64, usize, f64) {
    let [outer] = interface.widgets.as_slice() else {
        panic!(
            "expected one outer group widget, got {:?}",
            interface.widgets
        );
    };
    let BsbKind::Group {
        title: outer_title,
        children: outer_children,
        ..
    } = &outer.kind
    else {
        panic!("expected outer BSBGroup");
    };
    assert_eq!(outer_title, "Voice");
    let [inner] = outer_children.as_slice() else {
        panic!("expected one inner group widget");
    };
    let BsbKind::Group {
        title: inner_title,
        children,
        ..
    } = &inner.kind
    else {
        panic!("expected inner BSBGroup");
    };
    assert_eq!(inner_title, "Controls");
    let find = |name: &str| -> &BsbWidget {
        children
            .iter()
            .find(|w| w.name == name)
            .unwrap_or_else(|| panic!("missing BSB widget {name}"))
    };
    let freq_w = find("freq");
    let BsbKind::Knob {
        value: freq_val,
        binding: freq_binding,
        ..
    } = &freq_w.kind
    else {
        panic!("expected freq knob");
    };
    let mult_w = find("mult");
    let BsbKind::Dropdown {
        selected_index,
        items,
        ..
    } = &mult_w.kind
    else {
        panic!("expected mult dropdown");
    };
    let amp_w = find("amp");
    let BsbKind::Knob {
        value: amp_val,
        binding: amp_binding,
        ..
    } = &amp_w.kind
    else {
        panic!("expected amp knob");
    };
    let option_ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(option_ids, ["opt-unison", "opt-fifth"]);
    let identity = BsbIdentity {
        outer_group: outer.id.clone(),
        inner_group: inner.id.clone(),
        freq_widget: freq_w.id.clone(),
        freq_param: freq_binding
            .parameter_id
            .clone()
            .expect("freq parameter_id"),
        mult_widget: mult_w.id.clone(),
        amp_widget: amp_w.id.clone(),
        amp_param: amp_binding.parameter_id.clone().expect("amp parameter_id"),
    };
    (identity, *freq_val, *selected_index, *amp_val)
}

fn orchestra_menu(view: &mut VisualTestContext, selector: &'static str) {
    let row = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    context_menu(view, gpui::point(row.left() + gpui::px(4.), row.center().y));
}

fn assert_no_source_ids(identity: &BsbIdentity) {
    for id in identity.persistent_ids() {
        assert!(!id.is_empty(), "persistent BSB ID must not be empty");
        assert!(
            !BSB_LIBRARY_SOURCE_IDS.contains(&id),
            "library source ID {id} must not be reused"
        );
    }
}

fn verify_bsb_disk_wave(
    wave: &[u8],
    frequencies: [usize; 2],
    first_peak: std::ops::RangeInclusive<u16>,
    peak_ratio: std::ops::RangeInclusive<f64>,
) {
    let (rate, samples) = stereo_pcm16(wave);
    assert_eq!(rate, 32_000);
    assert!(
        (47_995..=48_005).contains(&samples.len()),
        "expected ~48000 stereo frames, got {}",
        samples.len()
    );
    for gap in [0..7500, 24_500..31_500] {
        let max_gap = samples[gap.clone()]
            .iter()
            .map(|s| s.unsigned_abs())
            .max()
            .unwrap();
        assert!(
            max_gap <= 1,
            "expected silence in {gap:?}, got max abs {max_gap}"
        );
    }
    let measure = |range: std::ops::Range<usize>,
                   hz: usize,
                   peak_range: std::ops::RangeInclusive<u16>|
     -> (usize, u16) {
        let tone = &samples[range];
        let expected_crossings = tone.len() * hz / rate as usize;
        let peak = tone.iter().map(|s| s.unsigned_abs()).max().unwrap();
        let crossings = tone
            .windows(2)
            .filter(|pair| pair[0] <= 0 && pair[1] > 0)
            .count();
        assert!(
            peak_range.contains(&peak),
            "expected peak in {peak_range:?}, got {peak}"
        );
        assert!(
            crossings.abs_diff(expected_crossings) <= 1,
            "expected {hz} Hz ({expected_crossings} upward crossings), got {crossings}"
        );
        (crossings, peak)
    };
    // The central 400 ms of each half-second note, starting at 0.25 and 1 s.
    let (crossings1, peak1) = measure(9600..22_400, frequencies[0], first_peak);
    let (crossings2, peak2) = measure(33_600..46_400, frequencies[1], 3600..=4300);
    let ratio = f64::from(peak1) / f64::from(peak2);
    assert!(
        peak_ratio.contains(&ratio),
        "expected copy 1 / copy 2 peak ratio in {peak_ratio:?}, got {ratio:.3} ({peak1}/{peak2})"
    );
    eprintln!(
        "Structured BSB WAV verified: frames={}, rate={rate}, copy1=(crossings={crossings1}, peak={peak1}), copy2=(crossings={crossings2}, peak={peak2}), ratio={ratio:.3}",
        samples.len()
    );
}

#[gpui::test]
fn library_interrupted_transfer_and_recovery_protect_project_and_clipboard(
    cx: &mut TestAppContext,
) {
    let xml = bsb_project_xml();
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let (_, project) = workbench(&mut view);
    let (before, initial_rev) = cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert!(!h.dirty());
        assert!(h.undo_label().is_none());
        assert!(h.redo_label().is_none());
        (p.instruments().to_vec(), h.document().revision())
    });

    // Populate Orchestra's local clipboard and the shared transfer slot.
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    assert!(cx.read(|cx| library_transfer::current(cx).is_some()));

    let assert_unchanged = |cx: &TestAppContext| {
        cx.read(|cx| {
            let p = project.read(cx);
            let h = p.history().unwrap();
            assert_eq!(p.instruments(), before.as_slice());
            assert_eq!(h.document().revision(), initial_rev);
            assert!(!h.dirty());
            assert!(h.undo_label().is_none());
            assert!(h.redo_label().is_none());
        });
    };
    assert_unchanged(cx);

    // Reserve simulates an in-flight library copy: Orchestra paste must not fall
    // back to the earlier local clipboard or mutate the project.
    let reserved_gen = cx.update(library_transfer::reserve);
    assert!(cx.read(|cx| {
        library_transfer::current(cx).is_none() && library_transfer::has_clipboard_value(cx)
    }));
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    assert_unchanged(cx);

    // Worker launch failure, refresh/reset, and panel retirement while reserved
    // must keep the reservation intact and never leak stale XML.
    let blocked = dir.path().join("blocked-profile");
    fs::write(&blocked, b"not a directory").unwrap();
    let panel = view.update(|_, cx| shell.read(cx).library_panels().unwrap().user.clone());
    view.update(|_, cx| {
        panel.update(cx, |p, cx| {
            p.use_disposable(Profile::at(&blocked, &dir.path().join("legacy")).unwrap());
            p.refresh(cx);
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(
            panel.read(cx).has_failure(),
            "expected blocked-profile worker refresh to record failure"
        );
    });
    view.update(|_, cx| panel.update(cx, |p, cx| p.retire(cx)));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(library_transfer::current(cx).is_none());
        assert!(library_transfer::has_clipboard_value(cx));
        assert_eq!(library_transfer::generation(cx), reserved_gen);
    });
    assert_unchanged(cx);

    // Stale Orchestra context menus opened before reserve, clear, or copy
    // replacement must be ignored safely without mutating project state.
    let payload = bsb_library_payload();
    let detached = || {
        Transfer::detached(
            LibraryType::Instrument,
            BSB_LIBRARY_LABEL.into(),
            payload.clone(),
        )
    };
    view.update(|_, cx| library_transfer::copy(detached(), cx));
    orchestra_menu(&mut view, "instrument-0");
    view.update(|_, cx| {
        library_transfer::reserve(cx);
    });
    click(&mut view, "orchestra-paste");
    assert_unchanged(cx);

    view.update(|_, cx| library_transfer::copy(detached(), cx));
    orchestra_menu(&mut view, "instrument-0");
    view.update(|_, cx| library_transfer::clear(cx));
    click(&mut view, "orchestra-paste");
    assert_unchanged(cx);

    view.update(|_, cx| library_transfer::copy(detached(), cx));
    orchestra_menu(&mut view, "instrument-0");
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(
                LibraryType::Instrument,
                "Replacement".into(),
                payload.replace(BSB_INSTRUMENT_NAME, "Replacement"),
            ),
            cx,
        );
    });
    click(&mut view, "orchestra-paste");
    assert_unchanged(cx);

    // Recovery: a subsequent valid detached transfer pastes cleanly.
    view.update(|_, cx| library_transfer::copy(detached(), cx));
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    let pasted = cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert!(h.dirty());
        assert_eq!(h.undo_label(), Some("Paste Instrument"));
        assert_eq!(p.instruments().len(), 2);
        let row = &p.instruments()[1];
        assert_eq!(row.arrangement_id, "2");
        assert_eq!(row.name, BSB_INSTRUMENT_NAME);
        let doc = h.document();
        let iface = doc.bsb_interface(&row.id).unwrap();
        let (identity, freq, mult, amp) = bsb_controls(&iface);
        assert_no_source_ids(&identity);
        assert_eq!((freq, mult, amp), (440.0, 0, 0.12));
        assert_eq!(
            doc.instrument_opcode_state(&row.id).unwrap().opcodes[0].code,
            VOICE_TONE_ORIGINAL
        );
        (row.clone(), identity)
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert_eq!(p.instruments(), before.as_slice());
        assert!(!h.dirty());
        assert!(h.undo_label().is_none());
        assert_eq!(h.redo_label(), Some("Paste Instrument"));
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[1], pasted.0);
        let (identity, ..) = bsb_controls(
            &p.history()
                .unwrap()
                .document()
                .bsb_interface(&pasted.0.id)
                .unwrap(),
        );
        assert_eq!(identity, pasted.1);
    });
    cx.update(library_transfer::clear);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7 on a disposable profile and project"]
fn library_bsb_instrument_copies_presets_udos_reopen_and_render(cx: &mut TestAppContext) {
    let xml = bsb_project_xml();
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let path = dir.path().join("score.blue");
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));

    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = library.get_root(LibraryType::Instrument).unwrap();
    let payload = bsb_library_payload();
    let node = library
        .create_item(
            LibraryType::Instrument,
            &root.id,
            BSB_LIBRARY_LABEL,
            &payload,
        )
        .unwrap();
    let stale_node = library
        .create_item(
            LibraryType::Instrument,
            &root.id,
            "Stale BSB Study",
            &payload,
        )
        .unwrap();
    let original = library.get_item_payload(&node.id).unwrap();
    assert_eq!(original.support_status, SupportStatus::Supported);

    let (_, project) = workbench(&mut view);
    let before = cx.read(|cx| project.read(cx).instruments().to_vec());
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].arrangement_id, "1");
    assert!(before[0].text.as_deref().unwrap().contains("ifreq = 220"));
    let panel = view.update(|_, cx| shell.read(cx).library_panels().unwrap().user.clone());
    view.update(|_, cx| {
        panel.update(cx, |panel, _| panel.use_disposable(profile.clone()));
    });

    // Real UI failing fetch_transfer against a deleted uncached row must set
    // the copy error status, keep clipboard reserved (no stale XML), and leave
    // the project untouched.
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let root_point = library_row_center(&mut view, &root.id);
    view.simulate_click(root_point, Modifiers::default());
    view.run_until_parked();
    let stale_snap = library.get_snapshot().unwrap();
    library
        .delete_node(
            &stale_node.id,
            stale_node.revision,
            std::slice::from_ref(&stale_node.id),
            stale_snap.content_revision,
        )
        .unwrap();
    let stale_point = library_row_center(&mut view, &stale_node.id);
    context_menu(&mut view, stale_point);
    click(&mut view, "library-copy");
    wait_until(
        &mut view,
        "Expected failing fetch_transfer to report copy issue",
        || {
            cx.read(|cx| {
                panel.read(cx).organization_status_text()
                    == Some(
                        "Cannot copy this item. Refresh and check its dependencies and pending edits.",
                    )
            })
        },
    );
    cx.read(|cx| {
        assert!(library_transfer::current(cx).is_none());
        assert!(library_transfer::has_clipboard_value(cx));
    });
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), before.as_slice());
        assert!(!p.history().unwrap().dirty());
    });

    // Real UI recovery: refresh Libraries to sync with the bumped SQLite revision
    // (expanded state is preserved, so deleted row disappears and surviving item
    // stays ready to copy).
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    view.update(|_, cx| panel.update(cx, |p, cx| p.refresh(cx)));
    view.run_until_parked();
    let item_point = library_row_center(&mut view, &node.id);
    let stale_selector: &'static str = format!("library-row-{}", stale_node.id).leak();
    assert!(
        view.debug_bounds(stale_selector).is_none(),
        "deleted library row must be gone after refresh"
    );
    context_menu(&mut view, item_point);
    click(&mut view, "library-copy");
    wait_until(&mut view, "SQLite BSB library copy did not settle", || {
        cx.read(|cx| library_transfer::current(cx).is_some())
    });
    cx.read(|cx| {
        let copied = library_transfer::current(cx).unwrap();
        assert_eq!(copied.name, BSB_LIBRARY_LABEL);
        assert_eq!(copied.kind, LibraryType::Instrument);
        assert_eq!(copied.xml, original.payload_xml);
    });

    // Interrupted transfer while reserved must not paste; recover via real UI copy.
    cx.update(library_transfer::reserve);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), before.as_slice());
        assert!(!p.history().unwrap().dirty());
    });
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let item_point = library_row_center(&mut view, &node.id);
    context_menu(&mut view, item_point);
    click(&mut view, "library-copy");
    wait_until(
        &mut view,
        "Recovered SQLite BSB copy did not settle",
        || cx.read(|cx| library_transfer::current(cx).is_some()),
    );
    cx.read(|cx| {
        let copied = library_transfer::current(cx).unwrap();
        assert_eq!(copied.xml, original.payload_xml);
    });

    // Real UI paste twice: assignment 2 (Copy 1) and assignment 3 (Copy 2).
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    orchestra_menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-paste");
    orchestra_menu(&mut view, "instrument-1");
    click(&mut view, "orchestra-paste");

    let (copy1_row, copy2_row, copy1_id, copy2_id, copy1_udo_key, copy2_udo_key) = cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert!(h.dirty());
        assert_eq!(h.undo_label(), Some("Paste Instrument"));
        let [orig, c1, c2] = p.instruments() else {
            panic!("expected original + 2 pasted BSB instruments");
        };
        assert_eq!(orig, &before[0]);
        assert_eq!(c1.arrangement_id, "2");
        assert_eq!(c2.arrangement_id, "3");
        assert_eq!(c1.name, BSB_INSTRUMENT_NAME);
        assert_eq!(c2.name, BSB_INSTRUMENT_NAME);
        assert_ne!(c1.id, c2.id);

        let doc = h.document();
        let (id1, f1, m1, a1) = bsb_controls(&doc.bsb_interface(&c1.id).unwrap());
        let (id2, f2, m2, a2) = bsb_controls(&doc.bsb_interface(&c2.id).unwrap());
        assert_eq!((f1, m1, a1), (440.0, 0, 0.12));
        assert_eq!((f2, m2, a2), (440.0, 0, 0.12));
        assert_no_source_ids(&id1);
        assert_no_source_ids(&id2);
        let mut persistent = std::collections::HashSet::new();
        for id in id1.persistent_ids().into_iter().chain(id2.persistent_ids()) {
            assert!(
                persistent.insert(id),
                "duplicate persistent ID across copies: {id}"
            );
        }
        assert_eq!(persistent.len(), 14);
        let op1 = &doc.instrument_opcode_state(&c1.id).unwrap().opcodes[0];
        let op2 = &doc.instrument_opcode_state(&c2.id).unwrap().opcodes[0];
        assert_eq!(op1.name, "VoiceTone");
        assert_eq!(op2.name, "VoiceTone");
        assert_ne!(op1.id, op2.id);
        assert_eq!(op1.code, VOICE_TONE_ORIGINAL);
        assert_eq!(op2.code, VOICE_TONE_ORIGINAL);
        (
            c1.clone(),
            c2.clone(),
            id1,
            id2,
            op1.id.clone(),
            op2.id.clone(),
        )
    });

    // Undo twice -> clean savepoint; redo twice -> exact identities restored.
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments(), before.as_slice());
        assert!(!p.history().unwrap().dirty());
    });
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        let doc = p.history().unwrap().document();
        assert_eq!(p.instruments()[1], copy1_row);
        assert_eq!(p.instruments()[2], copy2_row);
        let (id1, ..) = bsb_controls(&doc.bsb_interface(&copy1_row.id).unwrap());
        let (id2, ..) = bsb_controls(&doc.bsb_interface(&copy2_row.id).unwrap());
        assert_eq!(id1, copy1_id);
        assert_eq!(id2, copy2_id);
        assert_eq!(
            doc.instrument_opcode_state(&copy1_row.id).unwrap().opcodes[0].id,
            copy1_udo_key
        );
        assert_eq!(
            doc.instrument_opcode_state(&copy2_row.id).unwrap().opcodes[0].id,
            copy2_udo_key
        );
    });

    // Select Copy 1, recall nested preset "High", and edit its local VoiceTone UDO.
    let row1 = view.debug_bounds("instrument-1").unwrap();
    view.simulate_click(
        gpui::point(row1.left() + gpui::px(4.), row1.center().y),
        Modifiers::default(),
    );
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            project.read(cx).selected_instrument(),
            Some(copy1_row.id.as_str())
        );
    });
    if view.debug_bounds("orchestra-tab-interface").is_some() {
        click(&mut view, "orchestra-tab-interface");
    }
    click(&mut view, "bsb-presets");
    click(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-0-1");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "bsb-presets-manager-close");
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let iface = doc.bsb_interface(&copy1_row.id).unwrap();
        assert_eq!(iface.selected_preset_id.as_deref(), Some("preset-high"));
        let (_, freq, mult, amp) = bsb_controls(&iface);
        assert_eq!((freq, mult, amp), (300.0, 1, 0.16));
    });

    click(&mut view, "orchestra-tab-udo");
    click(&mut view, "opcode-row-0");
    let opcode_panel = cx.read(|cx| {
        shell
            .read(cx)
            .orchestra
            .as_ref()
            .unwrap()
            .read(cx)
            .opcodes
            .clone()
    });
    view.update(|window, cx| {
        opcode_panel
            .read(cx)
            .editor()
            .unwrap()
            .update(cx, |editor, cx| {
                editor.set_value(VOICE_TONE_EDITED, window, cx);
                editor.focus(window, cx);
            });
    });
    view.run_until_parked();
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();

    let assert_diverged = |cx: &TestAppContext| {
        cx.read(|cx| {
            let doc = project.read(cx).history().unwrap().document();
            let iface1 = doc.bsb_interface(&copy1_row.id).unwrap();
            assert_eq!(iface1.selected_preset_id.as_deref(), Some("preset-high"));
            let (_, f1, m1, a1) = bsb_controls(&iface1);
            assert_eq!((f1, m1, a1), (300.0, 1, 0.16));
            assert_eq!(
                doc.instrument_opcode_state(&copy1_row.id).unwrap().opcodes[0].code,
                VOICE_TONE_EDITED
            );

            let iface2 = doc.bsb_interface(&copy2_row.id).unwrap();
            assert!(iface2.selected_preset_id.is_none());
            let (_, f2, m2, a2) = bsb_controls(&iface2);
            assert_eq!((f2, m2, a2), (440.0, 0, 0.12));
            assert_eq!(
                doc.instrument_opcode_state(&copy2_row.id).unwrap().opcodes[0].code,
                VOICE_TONE_ORIGINAL
            );
        });
    };
    assert_diverged(cx);
    assert_eq!(library.get_node(&node.id).unwrap().revision, node.revision);
    assert_eq!(
        library.get_item_payload(&node.id).unwrap().payload_xml,
        original.payload_xml
    );

    // Undo and redo Copy 1's UDO edit and preset recall.
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        assert_eq!(
            doc.instrument_opcode_state(&copy1_row.id).unwrap().opcodes[0].code,
            VOICE_TONE_ORIGINAL
        );
        assert_eq!(
            doc.bsb_interface(&copy1_row.id)
                .unwrap()
                .selected_preset_id
                .as_deref(),
            Some("preset-high")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let iface = doc.bsb_interface(&copy1_row.id).unwrap();
        assert!(iface.selected_preset_id.is_none());
        let (_, f1, m1, a1) = bsb_controls(&iface);
        assert_eq!((f1, m1, a1), (440.0, 0, 0.12));
    });
    for _ in 0..2 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    assert_diverged(cx);

    // Save -> clean savepoint; edit Copy 1 ("Base") -> dirty; undo -> clean & unchanged on disk.
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = fs::read_to_string(&path).unwrap();
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    click(&mut view, "orchestra-tab-interface");
    click(&mut view, "bsb-presets");
    click(&mut view, "bsb-preset-manage");
    click(&mut view, "bsb-preset-row-0-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "bsb-presets-manager-close");
    cx.read(|cx| assert!(project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    assert_diverged(cx);

    // Verify generated CSD and saved XML contracts.
    let before_reopen = cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.history().unwrap().dirty());
        p.csd().expect("structured BSB copies must generate CSD")
    });
    assert_two_copy_bsb_csd(&before_reopen);

    for id in copy1_id
        .persistent_ids()
        .into_iter()
        .chain(copy2_id.persistent_ids())
    {
        assert!(saved.contains(id), "saved XML missing persistent ID {id}");
    }
    assert!(!saved.contains("instrument:"));
    assert!(!saved.contains("opcode:"));

    // Close window, clear clipboard, and reopen from Welcome.
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((shell, project));
    cx.update(library_transfer::clear);

    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (_shell, project) = workbench(&mut view);
    cx.read(|cx| {
        let p = project.read(cx);
        let h = p.history().unwrap();
        assert!(!h.dirty());
        assert!(h.undo_label().is_none());
        let doc = h.document();
        let reopened1 = &p.instruments()[1];
        let reopened2 = &p.instruments()[2];
        assert_ne!(reopened1.id, copy1_row.id);
        assert_ne!(reopened2.id, copy2_row.id);
        assert_ne!(reopened1.id, reopened2.id);

        let reopened_i1 = doc.bsb_interface(&reopened1.id).unwrap();
        let reopened_i2 = doc.bsb_interface(&reopened2.id).unwrap();
        assert_eq!(
            reopened_i1.selected_preset_id.as_deref(),
            Some("preset-high")
        );
        assert_eq!(reopened_i2.selected_preset_id, None);
        let (id1, f1, m1, a1) = bsb_controls(&reopened_i1);
        let (id2, f2, m2, a2) = bsb_controls(&reopened_i2);
        assert_eq!(id1, copy1_id);
        assert_eq!(id2, copy2_id);
        assert_eq!((f1, m1, a1), (300.0, 1, 0.16));
        assert_eq!((f2, m2, a2), (440.0, 0, 0.12));

        let op1 = &doc.instrument_opcode_state(&reopened1.id).unwrap().opcodes[0];
        let op2 = &doc.instrument_opcode_state(&reopened2.id).unwrap().opcodes[0];
        assert_ne!(op1.id, copy1_udo_key);
        assert_ne!(op2.id, copy2_udo_key);
        assert_ne!(op1.id, op2.id);
        assert_eq!(op1.code, VOICE_TONE_EDITED);
        assert_eq!(op2.code, VOICE_TONE_ORIGINAL);

        assert_eq!(p.csd().unwrap(), before_reopen);
    });

    let wave = dir.path().join("Structured BSB copies.wav");
    render(cx, &mut view, &wave);
    wait_until(&mut view, "Structured BSB WAV was not published", || {
        wave.is_file()
    });
    verify_bsb_disk_wave(
        &fs::read(&wave).unwrap(),
        [900, 440],
        4900..=5600,
        1.25..=1.42,
    );
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    assert_eq!(library.get_node(&node.id).unwrap().revision, node.revision);
    assert_eq!(
        library.get_item_payload(&node.id).unwrap().payload_xml,
        original.payload_xml
    );
    library.close().unwrap();
    crate::recents::flush(cx);
    cx.update(library_transfer::clear);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7 on a disposable profile and project"]
fn library_bsb_saved_knob_only_changes_the_next_transfer_and_render(cx: &mut TestAppContext) {
    use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};

    let (dir, shell, mut view) = test_support::open_score(cx, &bsb_project_xml(), true);
    let path = dir.path().join("score.blue");
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = library.get_root(LibraryType::Instrument).unwrap();
    let node = library
        .create_item(
            LibraryType::Instrument,
            &root.id,
            BSB_LIBRARY_LABEL,
            &bsb_library_payload(),
        )
        .unwrap();

    // Use persisted item bytes for each detached transfer. Only Orchestra
    // Paste publishes a project command. Neither note supplies a pitch p-field.
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let paste = |view: &mut VisualTestContext, row, xml| {
        let copy = Transfer::detached(node.library_type, node.display_name.clone(), xml);
        view.update(|_, cx| library_transfer::copy(copy, cx));
        orchestra_menu(view, row);
        click(view, "orchestra-paste");
    };
    let original = library.get_item_payload(&node.id).unwrap();
    assert_eq!(original.support_status, SupportStatus::Supported);
    paste(&mut view, "instrument-0", original.payload_xml.clone());

    let loaded = read_resource_xml(
        &original.payload_xml,
        &ResourceSource {
            kind: ResourceKind::Instrument,
            origin: ResourceOrigin::Library,
            label: node.display_name.clone(),
            id_prefix: "library".into(),
        },
    );
    assert!(loaded.report.ok, "{:?}", loaded.report);
    let resource = loaded.value.unwrap();
    let (identity, freq, mult, amp) = bsb_controls(&resource.bsb_interface().unwrap().unwrap());
    assert_eq!((freq, mult, amp), (440.0, 0, 0.12));
    let edit = resource
        .bsb_knob_edit(&identity.freq_widget, 660.0)
        .unwrap();
    let candidate = resource.edited_xml_with_bsb(&[], &[], &[edit]).unwrap();
    let saved = library
        .update_item(&node.id, node.revision, &node.display_name, &candidate)
        .unwrap();
    assert_eq!(saved.revision, node.revision + 1);
    library.close().unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let updated = library.get_item_payload(&node.id).unwrap();
    assert_eq!(updated.support_status, SupportStatus::Supported);
    assert_eq!(updated.payload_xml, candidate);
    paste(&mut view, "instrument-1", updated.payload_xml);
    library.close().unwrap();

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let (_, project) = workbench(&mut view);
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((shell, project));
    cx.update(library_transfer::clear);

    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (_, project) = workbench(&mut view);
    cx.read(|cx| {
        let p = project.read(cx);
        let doc = p.history().unwrap().document();
        let [_, first, second] = p.instruments() else {
            panic!("expected two transferred instruments");
        };
        for (row, assignment, hz) in [(first, "2", 440.0), (second, "3", 660.0)] {
            assert_eq!(row.arrangement_id, assignment);
            let interface = doc.bsb_interface(&row.id).unwrap();
            assert!(interface.selected_preset_id.is_none());
            let (identity, freq, mult, amp) = bsb_controls(&interface);
            assert_no_source_ids(&identity);
            assert_eq!((freq, mult, amp), (hz, 0, 0.12));
            let opcodes = doc.instrument_opcode_state(&row.id).unwrap();
            assert_eq!(opcodes.opcodes[0].code, VOICE_TONE_ORIGINAL);
        }
    });

    let wave = dir.path().join("Library knob copies.wav");
    render(cx, &mut view, &wave);
    wait_until(&mut view, "Library knob WAV was not published", || {
        wave.is_file()
    });
    verify_bsb_disk_wave(
        &fs::read(&wave).unwrap(),
        [440, 660],
        3600..=4300,
        0.99..=1.01,
    );
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    crate::recents::flush(cx);
}

fn library_row_center(view: &mut VisualTestContext, id: &str) -> Point<Pixels> {
    // VisualTestContext's debug selector accepts a process-lifetime string.
    let selector: &'static str = format!("library-row-{id}").leak();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(row) = view.debug_bounds(selector) {
            return row.center();
        }
        assert!(view.debug_bounds("library-browse-failure").is_none());
        assert!(Instant::now() < deadline, "Waiting for {selector}");
        drive(view);
    }
}

fn context_menu(view: &mut VisualTestContext, point: Point<Pixels>) {
    let mods = Modifiers::default();
    view.simulate_mouse_down(point, MouseButton::Right, mods);
    view.simulate_mouse_up(point, MouseButton::Right, mods);
    view.run_until_parked();
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7 on a disposable profile and project"]
fn library_generic_instrument_save_reopen_and_render(cx: &mut TestAppContext) {
    // The existing instrument remains in the project. The notes target only
    // assignment 2, which is created by the actual library paste.
    // Keep assignment 1 audible but at a different pitch, so a routing
    // regression cannot satisfy the transferred instrument's PCM checks.
    let xml = two_tone_disk_score()
        .replace("ifreq = p4", "ifreq = 220")
        .replace("i1 ", "i2 ");
    let (dir, shell, mut view) = test_support::open_score(cx, &xml, true);
    let path = dir.path().join("score.blue");
    cx.update(|cx| crate::recents::install_at(dir.path().join("recents.json"), cx));

    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut library, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = library.get_root(LibraryType::Instrument).unwrap();
    let payload = format!(
        r#"<instrument type="blue.orchestra.GenericInstrument"><name>{INSTRUMENT_NAME}</name><instrumentText>{BODY}</instrumentText></instrument>"#
    );
    let node = library
        .create_item(LibraryType::Instrument, &root.id, LIBRARY_LABEL, &payload)
        .unwrap();
    let original = library.get_item_payload(&node.id).unwrap();
    assert_eq!(original.support_status, SupportStatus::Supported);

    let (_, project) = workbench(&mut view);
    let before = cx.read(|cx| project.read(cx).instruments().to_vec());
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].arrangement_id, "1");
    assert!(before[0].text.as_deref().unwrap().contains("ifreq = 220"));
    view.update(|_, cx| {
        let panel = shell.read(cx).library_panels().unwrap().user.clone();
        panel.update(cx, |panel, _| panel.use_disposable(profile.clone()));
    });

    // Copy reads the saved payload via the real Libraries worker.
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    let root_point = library_row_center(&mut view, &root.id);
    view.simulate_click(root_point, Modifiers::default());
    view.run_until_parked();
    let item_point = library_row_center(&mut view, &node.id);
    context_menu(&mut view, item_point);
    click(&mut view, "library-copy");
    wait_until(&mut view, "SQLite library copy did not settle", || {
        cx.read(|cx| library_transfer::current(cx).is_some())
    });
    cx.read(|cx| {
        let copied = library_transfer::current(cx).unwrap();
        assert_eq!(copied.name, LIBRARY_LABEL);
        assert_eq!(copied.kind, LibraryType::Instrument);
        assert_eq!(copied.xml, original.payload_xml);
    });

    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let row = view.debug_bounds("instrument-0").unwrap();
    context_menu(
        &mut view,
        gpui::point(row.left() + gpui::px(4.), row.center().y),
    );
    click(&mut view, "orchestra-paste");
    let inserted = cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Paste Instrument"));
        let [original, inserted] = project.instruments() else {
            panic!("expected the original and the transferred instrument");
        };
        assert_eq!(original, &before[0]);
        assert_eq!(inserted.arrangement_id, "2");
        assert_eq!(inserted.name, INSTRUMENT_NAME);
        assert_eq!(inserted.text.as_deref(), Some(BODY));
        assert!(inserted.enabled);
        inserted.clone()
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(project.instruments(), before.as_slice());
        assert!(!project.history().unwrap().dirty());
    });
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[1], inserted));

    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = fs::read_to_string(&path).unwrap();
    let before_reopen = cx.read(|cx| {
        let project = project.read(cx);
        assert!(!project.history().unwrap().dirty());
        project.csd().expect("transferred instrument must generate")
    });
    assert!(before_reopen.contains(&format!("instr 2\t;{INSTRUMENT_NAME}")));
    assert!(before_reopen.contains("aLibraryTone poscil 0.12, p4"));

    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop((shell, project));
    cx.update(library_transfer::clear);

    // Reopen through the normal command with no library clipboard or worker.
    let mut view = welcome(cx);
    click(&mut view, "welcome-open");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let (_shell, project) = workbench(&mut view);
    cx.read(|cx| {
        let project = project.read(cx);
        let history = project.history().unwrap();
        assert!(!history.dirty());
        assert!(history.undo_label().is_none());
        let row = &project.instruments()[1];
        assert_eq!(row.arrangement_id, inserted.arrangement_id);
        assert_eq!(row.name, inserted.name);
        assert_eq!(row.kind, inserted.kind);
        assert_eq!(row.text, inserted.text);
        assert_eq!(row.enabled, inserted.enabled);
        assert_eq!(project.csd().unwrap(), before_reopen);
    });

    let wave = dir.path().join("Transferred instrument.wav");
    render(cx, &mut view, &wave);
    wait_until(
        &mut view,
        "Transferred instrument WAV was not published",
        || wave.is_file(),
    );
    verify_two_tone_disk_wave(&fs::read(&wave).unwrap());
    wait_for_render_worker(cx, &mut view);
    click(&mut view, "offline-dismiss");
    cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    assert_eq!(library.get_node(&node.id).unwrap().revision, node.revision);
    assert_eq!(
        library.get_item_payload(&node.id).unwrap().payload_xml,
        original.payload_xml
    );
    library.close().unwrap();
    crate::recents::flush(cx);
}
