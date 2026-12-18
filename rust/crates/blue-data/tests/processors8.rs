use blue_data::project::{HostNote, HostReply, HostRequest, ProjectDocument};
use serde_json::json;

fn project() -> ProjectDocument {
    let xml = include_str!("../../../../skills/blue-projects/assets/example.blue")
        .replace("<score>i1 0 2 440 0.2</score>", r#"<timeBehavior>2</timeBehavior>
        <noteProcessorChain>
            <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>  first  </code></noteProcessor>
            <noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>4</pfield><value>10</value></noteProcessor>
            <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>second</code></noteProcessor>
        </noteProcessorChain><score>i1 0 -2 440 0.2</score>"#);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "processor.blue", "processor");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

#[test]
fn opt_in_preserves_chain_order_and_signed_durations() {
    let doc = project();
    let before = doc.project().unwrap().save_xml();
    assert_eq!(
        doc.to_csd().unwrap_err().message,
        "PythonProcessor requires a Python host."
    );
    for disk in [false, true] {
        let mut calls = 0;
        let csd=doc.compile_with_host_options(disk,true,&mut |request| {
            calls+=1;
            let HostRequest::PythonProcessor{code, mut notes}=request else { panic!() };
            if calls==1 {
                assert_eq!(code,"  first  ");
                assert_eq!(serde_json::to_value(&notes).unwrap(),json!([{"pfields":["1","0","-2","440","0.2"],"subjectiveDuration":2.0,"tied":true}]));
                notes[0].pfields[1]="1".into();
                notes[0].subjective_duration=0.5;
                notes.push(HostNote{pfields:["1","0","1","220"].map(String::from).into(),subjective_duration:1.,tied:false});
            } else {
                assert_eq!(code,"second");
                assert_eq!(notes[0].pfields,["1","1","-2","450","0.2"]);
                assert_eq!(notes[1].pfields,["1","0","1","230"]);
            }
            Ok(HostReply::Notes{notes})
        }).unwrap();
        assert_eq!(calls, 2);
        assert!(csd.contains("i1\t1.0\t-0.5\t450\t0.2"));
        assert!(csd.contains("i1\t0.0\t1\t230"));
    }
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn invalid_results_stop_the_chain_and_leave_the_project_reusable() {
    let doc = project();
    let before = doc.project().unwrap().save_xml();
    let valid = HostNote {
        pfields: ["1", "0", "1", "123"].map(String::from).into(),
        subjective_duration: 1.,
        tied: false,
    };
    let mut replies = vec![
        Err("session failed".into()),
        Ok(HostReply::Text { text: "".into() }),
        Ok(HostReply::Notes {
            notes: vec![valid.clone(); 8193],
        }),
    ];
    let mut invalid = vec![];
    for (index, value) in [
        (0, "0"),
        (0, "1e2"),
        (1, "Inf"),
        (2, "oops"),
        (3, "NaN"),
        (3, "5\ni2 0 1"),
    ] {
        let mut note = valid.clone();
        note.pfields[index] = value.into();
        invalid.push(note);
    }
    for duration in [-1., f64::NAN, f64::INFINITY] {
        invalid.push(HostNote {
            subjective_duration: duration,
            ..valid.clone()
        });
    }
    invalid.push(HostNote {
        pfields: vec![],
        ..valid.clone()
    });
    replies.extend(invalid.into_iter().map(|note| {
        Ok(HostReply::Notes {
            notes: vec![valid.clone(), note],
        })
    }));
    for reply in replies {
        let mut once = Some(reply);
        let error = doc
            .compile_with_host_options(false, true, &mut |_| once.take().unwrap())
            .unwrap_err();
        assert!(error.message.contains("PythonProcessor"), "{error}");
        assert!(once.is_none());
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    doc.compile_with_host_options(false, true, &mut |_| Ok(HostReply::Notes { notes: vec![] }))
        .unwrap();
    assert!(serde_json::from_value::<HostReply>(json!({"kind":"notes","notes":[{"pfields":["1","0","1"],"subjectiveDuration":1,"tied":false,"unknown":0}]})).is_err());
}

#[test]
fn unsupported_processor_prevents_on_load_requests_on_its_branch() {
    let chain = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>missing</code></noteProcessor></noteProcessorChain>"#;
    for marker in [
        "<score>",
        "<name>SoundObject Layer Group</name>",
        r#"<soundLayer name="Layer 1">"#,
        "<name>Sine Phrase</name>",
    ] {
        let xml = include_str!("../../../parity/scripted.blue")
            .replace(marker, &format!("{marker}{chain}"));
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "processor.blue", "processor");
        assert!(report.ok, "{:?}", report.diagnostics);
        let error = doc
            .compile_with_host(false, &mut |request| {
                panic!("Unexpected {request:?} for {marker}")
            })
            .unwrap_err();
        assert_eq!(error.message, "PythonProcessor requires a Python host.");
    }
}

#[test]
fn identity_processor_preserves_turnoff_and_literal_macro_fields() {
    let xml = include_str!("../../../../skills/blue-projects/assets/example.blue").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<timeBehavior>2</timeBehavior>
        <noteProcessorChain>
          <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>pass</code></noteProcessor>
        </noteProcessorChain><score>i-1 0 0.01 $VELO.</score>"#,
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "processor.blue", "test").ok);
    let csd = doc
        .compile_with_host_options(false, true, &mut |request| {
            let HostRequest::PythonProcessor { notes, .. } = request else {
                panic!()
            };
            Ok(HostReply::Notes { notes })
        })
        .unwrap();
    assert!(csd.contains("i-1\t0.0\t0.01\t$VELO."), "{csd}");
}
