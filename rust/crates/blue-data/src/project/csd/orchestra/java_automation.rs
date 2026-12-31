//! Direct comparison with v1. Feeding raw curves through project XML would
//! snap the points before sampling them and change what these cases test.
use super::Orchestra;
use crate::project::{
    mixer::{Parameter, Resolution},
    xml::{Element, Writer},
};
use std::collections::{BTreeMap, BTreeSet};

type Row<'a> = BTreeMap<&'static str, &'a str>;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../fixtures/java-blue-automation-parity/v1/",
            $name
        ))
    };
}

fn corpus() -> BTreeMap<&'static str, Vec<Row<'static>>> {
    let manifest: serde_json::Value = serde_json::from_str(fixture!("manifest.json")).unwrap();
    assert_eq!(manifest["schemaVersion"], 1);
    let mut sections = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let mut categories = BTreeMap::new();
    let mut origins = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for (name, table) in [
        ("realtime", fixture!("realtime.tsv")),
        ("resolution", fixture!("resolution.tsv")),
        ("offline", fixture!("offline.tsv")),
    ] {
        let mut lines = table.lines();
        let header = lines.next().unwrap();
        let mut rows = Vec::new();
        for line in lines {
            let row: Row = header.split('\t').zip(line.split('\t')).collect();
            assert_eq!(row.len(), line.split('\t').count(), "{line}");
            assert_eq!(row.len(), header.split('\t').count(), "{line}");
            assert!(ids.insert(row["caseId"]), "{row:?}");
            *categories.entry(row["category"]).or_insert(0) += 1;
            *origins.entry(row["origin"]).or_insert(0) += 1;
            rows.push(row);
        }
        counts.insert(name, rows.len());
        sections.insert(name, rows);
    }
    assert_eq!(
        manifest["counts"],
        serde_json::json!({
            "total": ids.len(), "bySection": counts, "byOrigin": origins, "byCategory": categories
        })
    );
    sections
}

fn double(bits: &str) -> f64 {
    assert_eq!(bits.len(), 16);
    f64::from_bits(u64::from_str_radix(bits, 16).unwrap())
}

fn points(text: &str) -> Vec<(f64, f64)> {
    text.split_terminator(';')
        .map(|pair| {
            let (x, y) = pair.split_once(':').unwrap();
            (double(x), double(y))
        })
        .collect()
}

fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

// The v1 text fields are base64 of exact UTF-8. Keep decoding local to tests.
fn text(encoded: &str) -> String {
    let mut bytes = Vec::new();
    let (mut buffer, mut count) = (0u16, 0);
    for c in encoded.trim_end_matches('=').bytes() {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("Invalid base64: {encoded}"),
        };
        buffer = (buffer << 6) | u16::from(digit);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((buffer >> count) as u8);
        }
    }
    String::from_utf8(bytes).unwrap()
}

fn attributes(bd: &str, legacy: &str) -> String {
    [("bdresolution", bd), ("resolution", legacy)]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!(r#" {key}="{value}""#))
        .collect()
}

#[test]
fn decimal_resolution_and_parameter_xml() {
    for row in &corpus()["resolution"] {
        let bd = row["parameterBdText"];
        let legacy = row["parameterLegacyText"];
        let line = attributes(row["lineBdText"], row["lineLegacyText"]);
        // Same fixed raw points and bounds as FixtureGenerator.parameterXml.
        let xml = format!(
            r#"<parameter uniqueId="p" name="testParam" automationEnabled="true" value="0.5"{}>
           <line version="2" min="0" max="1"{line}>
           <linePoint x="0" y="0.13"/><linePoint x="0.5" y="0.47"/><linePoint x="1" y="0.91"/>
           </line></parameter>"#,
            attributes(bd, legacy)
        );
        let parameter = match row["operation"] {
            "parse" | "snap" => None,
            "parameter-load-save" | "legacy-normalize" => {
                Some(Parameter::read(&Element::parse(&xml).unwrap(), ""))
            }
            _ => panic!("{row:?}"),
        };
        let decimal = match &parameter {
            Some(result) => result
                .as_ref()
                .ok()
                .map(|p| p.automation.stored_curve().1.clone()),
            None => Resolution::decimal(bd),
        };
        // Java can represent scales outside the portable ±15 contract.
        let unsupported = matches!(
            row["caseId"],
            "c-res-legacy-14"
                | "c-res-parse-14"
                | "c-res-parse-15"
                | "c-res-parse-17"
                | "c-res-parse-36"
                | "c-res-param-scale-19"
                | "c-res-snap-scale-19"
                | "c-res-snap-underflow-resolution"
        );
        match (row["expectedKind"], row["expectedCategory"]) {
            ("bits", "") if !unsupported => {}
            ("exception", "INVALID_DECIMAL_SYNTAX" | "DECIMAL_SCALE_OVERFLOW") | ("bits", "") => {
                assert!(decimal.is_none(), "{row:?}");
                if let Some(result) = parameter {
                    let error = result.unwrap_err();
                    assert!(
                        error
                            .message
                            .contains("decimal resolution outside supported scale"),
                        "{row:?}"
                    );
                }
                continue;
            }
            _ => panic!("{row:?}"),
        }
        let decimal = decimal.unwrap_or_else(|| panic!("{row:?}"));
        if row["operation"] == "snap" {
            let snapped = decimal.normalize_line_value(
                double(row["snapValueBits"]),
                double(row["snapMinBits"]),
                double(row["snapMaxBits"]),
            );
            assert_eq!(bits(snapped), row["expectedSnapBits"], "{row:?}");
            continue;
        }
        assert_eq!(
            decimal.decimal_parts(),
            (
                row["expectedCoefficient"].parse().unwrap(),
                row["expectedScale"].parse().unwrap()
            ),
            "{row:?}"
        );
        assert_eq!(decimal.text, row["expectedCanonicalText"], "{row:?}");
        assert_eq!(bits(decimal.value), row["expectedDoubleBits"], "{row:?}");
        assert_eq!(
            decimal.value > 0.,
            row["expectedActivation"] == "1",
            "{row:?}"
        );
        if row["operation"] == "parameter-load-save" {
            let parameter = parameter.unwrap().unwrap();
            let mut writer = Writer::default();
            parameter.write(&mut writer);
            let output = Element::parse(&writer.finish()).unwrap();
            assert_eq!(
                output.require_attr("bdresolution").unwrap(),
                text(row["expectedParameterSaveBase64"]),
                "{row:?}"
            );
            assert_eq!(
                output
                    .required("line")
                    .unwrap()
                    .require_attr("bdresolution")
                    .unwrap(),
                text(row["expectedLineSaveBase64"]),
                "{row:?}"
            );
            let actual = parameter
                .automation
                .points
                .iter()
                .map(|&(x, y)| format!("{}:{}", bits(x), bits(y)))
                .collect::<Vec<_>>()
                .join(";");
            assert_eq!(actual, row["expectedLinePointsBits"], "{row:?}");
        }
    }
}

fn raw_curve(row: &Row) -> Option<Parameter> {
    let resolution = Resolution::decimal(row["resolutionText"]);
    if matches!(
        row["resolutionText"],
        "1E-400"
            | "1E-19"
            | "7.410984687618698E-324"
            | "0.123456789012345678901"
            | "0.123456789012345678901234"
            | "0.0000000000000000001"
    ) {
        assert!(resolution.is_none(), "{row:?}");
        return None;
    }
    let mut p = Parameter::from_control(
        "p".into(),
        "testParam".into(),
        0.,
        1.,
        0.,
        resolution.unwrap_or_else(|| panic!("{row:?}")),
    );
    p.automation.points = points(row["pointsBits"]);
    p.automation.enabled = row["category"] != "disabled";
    Some(p)
}

fn realtime(row: &Row) -> bool {
    assert_eq!(row["curve"], "LINEAR");
    let Some(p) = raw_curve(row) else {
        return false;
    };
    let time = if row["sampleRateBits"].is_empty() {
        double(row["evaluationTimeBits"])
    } else {
        let time = double(row["sampleNumberBits"]) / double(row["sampleRateBits"]);
        assert_eq!(bits(time), row["evaluationTimeBits"], "{row:?}");
        time
    };
    let actual = p.automation.value_at(time);
    match row["expectedKind"] {
        "bits" => assert_eq!(bits(actual), row["expectedBits"], "{row:?}"),
        // Same boundary as Electron. The raw evaluator retains a nonfinite
        // result while XML and compilation reject nonfinite input.
        "exception" => {
            assert_eq!(
                row["expectedCategory"], "NON_FINITE_AUTOMATION_INPUT",
                "{row:?}"
            );
            assert!(!actual.is_finite(), "{row:?}");
        }
        _ => panic!("{row:?}"),
    }
    true
}

#[test]
fn realtime_binary64() {
    let mut accepted = 0;
    for row in &corpus()["realtime"] {
        if realtime(row) {
            accepted += 1;
        }
    }
    assert_eq!(accepted, 1837);
}

#[test]
#[should_panic(expected = "c-rt-ascending")]
fn one_changed_bit_fails() {
    let mut row: Row = corpus()["realtime"]
        .iter()
        .find(|r| r["caseId"] == "c-rt-ascending")
        .unwrap()
        .clone();
    let changed = double(row["expectedBits"]).to_bits() ^ 1;
    let replacement = format!("{changed:016x}");
    row.insert("expectedBits", &replacement);
    assert!(realtime(&row));
}

#[test]
fn disk_initialization_and_events() {
    for row in &corpus()["offline"] {
        assert_eq!(row["expectedKind"], "bits", "{row:?}");
        let Some(p) = raw_curve(row) else {
            assert_eq!(row["caseId"], "c-off-init-subnormal", "{row:?}");
            continue;
        };
        let start = double(row["renderStartBits"]);
        let end = double(row["renderEndBits"]);
        let id = row["instrumentId"].parse().unwrap();
        let mut orchestra = Orchestra {
            start,
            next_id: id,
            parameter_base: id as usize,
            ..Default::default()
        };
        let initial = if p.automation.enabled {
            p.automation.value_at(start)
        } else {
            p.automation.fixed
        };
        assert_eq!(bits(initial), row["expectedInitialBits"], "{row:?}");
        orchestra.register_parameters(&[p], true, false);
        assert_eq!(
            orchestra.parameter_init,
            text(row["expectedInitializationBase64"]),
            "{row:?}"
        );
        let mut lines = Vec::new();
        let result = orchestra.emit_automation(&mut lines, end - start);
        if matches!(
            row["caseId"],
            "c-off-repeat-times" | "c-off-zero-step-clipped" | "c-off-zero-step-open"
        ) {
            // Java clips out the non-finite event in one fixture. Reject the
            // zero-step source in all three, regardless of the render range.
            let java = text(row["expectedScoreBase64"]);
            if row["caseId"] == "c-off-zero-step-clipped" {
                assert!(java.is_empty(), "{row:?}");
            } else {
                assert!(java.contains("\t∞\t"), "{row:?}");
            }
            assert_eq!(
                result.unwrap_err().message,
                "Zero-step automation segment.",
                "{row:?}"
            );
            continue;
        }
        result.unwrap_or_else(|e| panic!("{row:?}: {e}"));
        // Java stores pre-Note fragments. Electron writes integral starts
        // with .0 and expands stepped durations from .0001 to 0.0001.
        let score = text(row["expectedScoreBase64"]);
        assert!(score.is_empty() || score.ends_with('\n'), "{row:?}");
        let expected = score
            .split_terminator('\n')
            .map(|line| {
                let mut fields = line.split('\t').map(str::to_owned).collect::<Vec<_>>();
                if !fields[1].contains('.') {
                    fields[1].push_str(".0");
                }
                if fields[2] == ".0001" {
                    fields[2].insert(0, '0');
                }
                fields.join("\t")
            })
            .collect::<Vec<_>>();
        assert_eq!(lines, expected, "{row:?}");
    }
}
