//! Payload classification, hashing, Unicode NFKC validation, UUIDs, and UTC timestamps.
use crate::libraries::{Error, LibraryType, SupportStatus};
use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    time::{SystemTime, UNIX_EPOCH},
};
use unicode_normalization::UnicodeNormalization;

pub(super) const MAX_NAME_BYTES: usize = 64 * 1024;
pub(super) const MAX_XML_BYTES: usize = 16 * 1024 * 1024;
pub(super) const MAX_XML_NODES: u32 = 200_000;

#[derive(Clone, Debug)]
pub(super) struct ClassifiedPayload {
    pub embedded_name: Option<String>,
    pub object_type: String,
    pub support_status: SupportStatus,
    pub support_reason_code: Option<String>,
    pub support_message: Option<String>,
    pub diagnostics: Vec<Value>,
    pub raw_xml: String,
    pub raw_hash: String,
    pub canonical_content_hash: String,
    pub preview_json: String,
    pub dependency_json: String,
}

/// Exact 32-bit FNV-1a lowercase hex fingerprint matching `@blue/data`'s `stableTextHash`.
pub(super) fn stable_text_hash(value: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for &byte in value.as_bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(super) fn normalize_search_name(value: &str) -> String {
    value.nfkc().collect::<String>().to_lowercase()
}

fn has_control_chars(value: &str) -> bool {
    value.chars().any(|ch| {
        let code = ch as u32;
        code <= 0x1f || code == 0x7f
    })
}

pub(super) fn validate_display_name(value: &str) -> Result<String, Error> {
    let trimmed = value.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return Err(Error::Rejected("Invalid library node name".into()));
    }
    Ok(trimmed.to_owned())
}

pub(super) fn check_display_name_limits(value: &str) -> Result<(), Error> {
    if value.contains('\0') {
        return Err(Error::Rejected("Expected a valid string argument.".into()));
    }
    if value.len() > MAX_NAME_BYTES || normalize_search_name(value.trim()).len() > MAX_NAME_BYTES {
        return Err(Error::Rejected(
            "The library display name or normalized search name exceeds the 64 KiB limit.".into(),
        ));
    }
    Ok(())
}

/// Display-name rule matching Electron's LibraryTree, New Folder, and `rust/libraries/helper.ts`.
pub(super) fn validate_tree_name(value: &str) -> Result<String, Error> {
    check_display_name_limits(value)?;
    let normalized = value.nfkc().collect::<String>();
    let name = normalized.trim();
    if name.is_empty() {
        return Err(Error::Rejected("A name is required.".into()));
    }
    if name.encode_utf16().count() > 255 {
        return Err(Error::Rejected(
            "Names must be 255 characters or fewer.".into(),
        ));
    }
    if name.chars().any(|ch| {
        let code = ch as u32;
        code < 32 || code == 127 || ch == '/' || ch == '\\'
    }) {
        return Err(Error::Rejected(
            "Names cannot contain slashes or control characters.".into(),
        ));
    }
    Ok(name.to_owned())
}

pub(super) fn uuid_v4() -> Result<String, Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|err| Error::Rejected(format!("Could not generate library ID: {err}")))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15],
    ))
}

/// UTC ISO-8601 timestamp (`YYYY-MM-DDTHH:MM:SS.sssZ`) matching JS `new Date().toISOString()`.
pub(super) fn iso_now() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = duration.as_secs() as i64;
    let millis = duration.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Howard Hinnant's civil date from Unix epoch days.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

pub(super) fn expected_root_element(library_type: LibraryType) -> &'static str {
    match library_type {
        LibraryType::Instrument => "instrument",
        LibraryType::Udo => "udo",
        LibraryType::SoundObject => "soundObject",
        LibraryType::Effect => "effect",
    }
}

pub(super) fn resource_kind(library_type: LibraryType) -> ResourceKind {
    match library_type {
        LibraryType::Instrument => ResourceKind::Instrument,
        LibraryType::Udo => ResourceKind::Udo,
        LibraryType::SoundObject => ResourceKind::SoundObject,
        LibraryType::Effect => ResourceKind::Effect,
    }
}

pub(super) fn extract_embedded_name(
    library_type: LibraryType,
    element: roxmltree::Node<'_, '_>,
) -> Option<String> {
    let target = if library_type == LibraryType::Udo {
        "opcodeName"
    } else {
        "name"
    };
    let mut matches = element
        .children()
        .filter(|child| child.is_element() && child.tag_name().name() == target);
    let node = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    if node.attributes().next().is_some() || node.children().any(|child| child.is_element()) {
        return None;
    }
    let text = node.children().fold(String::new(), |mut acc, child| {
        if child.is_text()
            && let Some(part) = child.text()
        {
            acc.push_str(part);
        }
        acc
    });
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn determine_object_type(library_type: LibraryType, element: roxmltree::Node<'_, '_>) -> String {
    match library_type {
        LibraryType::Instrument | LibraryType::SoundObject => {
            element.attribute("type").unwrap_or("unknown").to_owned()
        }
        LibraryType::Udo => "OpcodeDefinition".to_owned(),
        LibraryType::Effect => "Effect".to_owned(),
    }
}

fn available_str(value: Option<&str>) -> Value {
    match value {
        Some(v) if !v.is_empty() => json!({ "state": "available", "value": v }),
        _ => json!({ "state": "unavailable", "reason": "Not safely available" }),
    }
}

fn available_num(value: Option<f64>) -> Value {
    match value {
        Some(v) if v.is_finite() => json!({ "state": "available", "value": v }),
        _ => json!({ "state": "unavailable", "reason": "Not safely available" }),
    }
}

fn extract_beat_duration(canonical_xml: &str) -> Option<f64> {
    let doc = roxmltree::Document::parse_with_options(
        canonical_xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            ..Default::default()
        },
    )
    .ok()?;
    let root = doc.root_element();
    let sd = root
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "subjectiveDuration")?;
    if let Some(unit) = sd.attribute("type") {
        if unit != "BEATS" {
            return None;
        }
        return sd
            .children()
            .find(|child| child.has_tag_name("csoundBeats"))?
            .text()?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite());
    }
    if let Some(tb) = sd
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "timeBase")
    {
        if tb.text().map(str::trim) != Some("BEATS") {
            return None;
        }
        let val = sd
            .children()
            .find(|c| c.is_element() && c.tag_name().name() == "value")?;
        return val
            .text()?
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite());
    }
    let text = sd.text()?.trim();
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub(super) fn classify_library_payload(
    library_type: LibraryType,
    raw_xml: &str,
    source_label: &str,
    xml_path: &str,
) -> Result<ClassifiedPayload, Error> {
    let doc = roxmltree::Document::parse_with_options(
        raw_xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|err| Error::Rejected(format!("Invalid XML at {}: {}", err.pos(), err)))?;
    let root = doc.root_element();
    classify_element(library_type, root, raw_xml, source_label, xml_path)
}

pub(super) fn classify_element(
    library_type: LibraryType,
    element: roxmltree::Node<'_, '_>,
    raw_xml: &str,
    source_label: &str,
    xml_path: &str,
) -> Result<ClassifiedPayload, Error> {
    let embedded_name = extract_embedded_name(library_type, element);
    let source = ResourceSource {
        kind: resource_kind(library_type),
        origin: ResourceOrigin::Library,
        label: source_label.to_owned(),
        id_prefix: "library".to_owned(),
    };
    let load = read_resource_xml(raw_xml, &source);
    let root_name = element.tag_name().name();
    let root_prefix = format!("/{root_name}");
    let ok = load.value.is_some();
    let canonical = load.value.as_ref().map(|res| res.save_xml());

    let object_type = if library_type == LibraryType::SoundObject
        && canonical.as_deref().is_some_and(|xml| {
            roxmltree::Document::parse(xml).ok().is_some_and(|d| {
                d.root_element().attribute("type") == Some("blue.soundObject.Machine")
            })
        }) {
        "blue.soundObject.Machine".to_owned()
    } else {
        determine_object_type(library_type, element)
    };

    let mut diagnostics = Vec::with_capacity(load.report.diagnostics.len());
    let mut message_lines = Vec::with_capacity(load.report.diagnostics.len());
    let mut first_code: Option<String> = None;

    for diag in &load.report.diagnostics {
        let diag_path = diag.issue.path.strip_prefix(&root_prefix).map_or_else(
            || format!("{xml_path}{}", diag.issue.path),
            |rest| format!("{xml_path}{rest}"),
        );
        let (severity, code, message, recovery) = if !ok {
            if first_code.is_none() {
                first_code = Some(diag.issue.code.clone());
            }
            (
                "warning",
                "L-ARCHIVE".to_owned(),
                format!(
                    "Archived unsupported {}: {}",
                    library_type.as_str(),
                    diag.issue.message
                ),
                format!(
                    "Original XML is retained for exact export. Typed editing and project insertion are disabled. {}",
                    diag.issue.recovery
                ),
            )
        } else {
            (
                "warning",
                diag.issue.code.clone(),
                diag.issue.message.clone(),
                diag.issue.recovery.clone(),
            )
        };
        message_lines.push(format!(
            "{}: {}: {} {}",
            source_label, diag_path, message, recovery
        ));
        diagnostics.push(json!({
            "code": code,
            "severity": severity,
            "path": diag_path,
            "message": message,
            "recovery": recovery,
        }));
    }

    let support_reason_code = if ok {
        None
    } else if first_code.as_deref() == Some("type") {
        Some("unknown-type".to_owned())
    } else {
        Some("unknown-nested-content".to_owned())
    };
    let support_message = if message_lines.is_empty() {
        None
    } else {
        Some(message_lines.join("\n"))
    };

    let duration_value = if library_type == LibraryType::SoundObject {
        canonical.as_deref().and_then(extract_beat_duration)
    } else {
        None
    };

    let raw_hash = stable_text_hash(raw_xml);
    let canonical_content_hash = stable_text_hash(canonical.as_deref().unwrap_or(raw_xml));

    let mut preview = Map::new();
    preview.insert("name".into(), available_str(embedded_name.as_deref()));
    preview.insert("objectType".into(), available_str(Some(&object_type)));
    preview.insert("duration".into(), available_num(duration_value));

    let preview_json = serde_json::to_string(&preview).unwrap_or_else(|_| "{}".into());
    let dependency_json = r#"{"itemOwned":[],"unresolvedExternal":[]}"#.to_owned();

    Ok(ClassifiedPayload {
        embedded_name,
        object_type,
        support_status: if ok {
            SupportStatus::Supported
        } else {
            SupportStatus::Unsupported
        },
        support_reason_code,
        support_message,
        diagnostics,
        raw_xml: raw_xml.to_owned(),
        raw_hash,
        canonical_content_hash,
        preview_json,
        dependency_json,
    })
}

pub(super) fn validate_library_item_xml(
    library_type: LibraryType,
    raw_xml: &str,
) -> Result<(), Error> {
    if raw_xml.len() > MAX_XML_BYTES {
        return Err(Error::Rejected(
            "The library item XML exceeds the 16 MiB limit.".into(),
        ));
    }
    if raw_xml.contains('\0') {
        return Err(Error::Rejected(
            "The library item XML contains a null character.".into(),
        ));
    }
    let expected = expected_root_element(library_type);
    let doc = roxmltree::Document::parse_with_options(
        raw_xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|err| Error::Rejected(format!("Invalid XML at {}: {}", err.pos(), err)))?;
    let root = doc.root_element();
    if root.tag_name().name() != expected {
        return Err(Error::Rejected(format!(
            "Expected a <{expected}> XML document."
        )));
    }
    if raw_xml.starts_with('\u{feff}') {
        return Err(Error::Rejected(
            "A library item cannot contain a leading byte order mark".into(),
        ));
    }
    if raw_xml.trim_start().starts_with("<?xml") {
        return Err(Error::Rejected(
            "XML declarations are not allowed inside library items".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod duration_tests {
    use super::extract_beat_duration;

    #[test]
    fn canonical_duration_preview_only_exposes_beats() {
        let preview = |unit: &str, field: &str| {
            extract_beat_duration(&format!(
                r#"<soundObject><subjectiveDuration type="{unit}"><{field}>7.5</{field}></subjectiveDuration></soundObject>"#
            ))
        };
        assert_eq!(preview("BEATS", "csoundBeats"), Some(7.5));
        assert_eq!(preview("SECONDS", "totalSeconds"), None);
        assert_eq!(preview("SECONDS", "csoundBeats"), None);
    }
}
