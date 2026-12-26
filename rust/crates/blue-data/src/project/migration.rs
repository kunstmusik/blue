//! Project-wide XML upgrades. Moved elements retain their original diagnostic paths.
mod audio_layers;
mod panning;
use super::timing;
use super::xml::{Element, Issue, Result};

const SECTIONS: &[&str] = &[
    "projectProperties",
    "arrangement",
    "mixer",
    "tables",
    "soundObjectLibrary",
    "globalOrcSco",
    "opcodeList",
    "udo",
    "liveData",
    "score",
    "clips",
    "scratchPadData",
    "noteProcessorChainMap",
    "renderStartTime",
    "renderEndTime",
    "markersList",
    "loopRendering",
    "midiInputProcessor",
    "pluginData",
];

fn version(raw: &str) -> Option<([u32; 3], bool)> {
    let (numeric, preview) = match raw.split_once('_') {
        None => (raw, false),
        Some((n, "dev")) => (n, true),
        Some((n, suffix))
            if suffix
                .strip_prefix("beta")
                .is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit())) =>
        {
            (n, true)
        }
        _ => return None,
    };
    let mut parts = [0; 3];
    for (i, part) in numeric.split('.').enumerate() {
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(i)? = part.parse().ok()?;
    }
    Some((parts, preview))
}

pub(super) fn prepare(root: &mut Element, warnings: &mut Vec<Issue>) -> Result<()> {
    if root.name != "blueData" {
        return Err(root.issue(
            "root",
            Some(&root.name),
            None,
            &format!("Expected root element \"blueData\", got \"{}\".", root.name),
            "Open this XML through its matching resource loader.",
        ));
    }
    let mut raw = SECTIONS.to_vec();
    raw.extend(["tempo", "timeContext", "soundObject", "instrumentLibrary"]);
    root.shape(&["version"], &raw, &[])?;
    let token = root.attr("version").unwrap_or("0");
    let (parts, preview) = version(token).ok_or_else(|| {
        root.issue(
            "value",
            Some("@version"),
            Some(token),
            "Invalid project version syntax.",
            "Supply a supported numeric project version, optionally with a beta suffix or the historical _dev suffix.",
        )
    })?;
    super::instrument::resolve_library(root)?;
    let before = |v| parts < v || (parts == v && preview);
    if before([2, 1, 10]) {
        upgrade_full_scale(root)?;
    }

    // The 2.3 upgrader wrapped a root PolyObject in Score. Older per-object
    // timing fields belong to the new Score, independently of nested state.
    if let Some(mut group) = root.take("soundObject") {
        if root.one("score").is_some() {
            return Err(group.issue(
                "conflict",
                if before([2, 3, 0]) {
                    None
                } else {
                    Some("soundObject")
                },
                None,
                "Legacy root PolyObject competes with an existing Score.",
                "Combine the score content in a compatible historical editor before loading.",
            ));
        }
        if !before([2, 3, 0]) {
            return Err(group.issue(
                "member",
                Some("soundObject"),
                None,
                "Root SoundObject was not converted by the versioned project migrations.",
                "Save the PolyObject inside the canonical Score structure in a compatible editor.",
            ));
        }
        if !matches!(
            group.attr("type"),
            Some("blue.soundObject.PolyObject" | "PolyObject")
        ) {
            return Err(group.issue(
                "type",
                Some("@type"),
                Some(group.attr("type").unwrap_or("")),
                "Legacy root soundObject must be a PolyObject.",
                "Convert the root to the supported Score structure.",
            ));
        }
        let mut score = Element::container("score", group.path.clone());
        score
            .children
            .push(timing::extract_state(&mut group, true)?);
        score.children.push(group);
        root.children.push(score);
    }

    let mut props = root.take("projectProperties").unwrap_or_else(|| {
        Element::container("projectProperties", "/blueData/projectProperties[1]".into())
    });
    if root.one("score").is_none()
        && let Some(source) = root.one("timeContext").or_else(|| root.one("tempo"))
    {
        root.children
            .push(Element::container("score", source.path.clone()));
    }
    let Some(mut score) = root.take("score") else {
        // Leave an omitted score distinct from an explicitly empty score.
        root.children.push(props);
        timing::prepare_states(root, warnings)?;
        return root.shape(&["version"], SECTIONS, &[]);
    };
    if let Some(duplicate) = score.many("timeContext").nth(1) {
        return Err(duplicate.issue(
            "cardinality",
            Some("timeContext"),
            None,
            "Duplicate singleton timeContext.",
            "Keep one unambiguous value.",
        ));
    }
    if before([2, 3, 0]) {
        upgrade_pattern_layers(&mut score)?;
    }
    let mut old = root.take("timeContext");
    let mut current = score.take("timeContext");
    for context in old.iter_mut().chain(current.iter_mut()) {
        reconcile(context, &mut props, warnings)?;
    }
    if let (Some(legacy), Some(active)) = (&old, &current)
        && !timing::equivalent_contexts(legacy, active)?
    {
        return Err(legacy.issue(
            "conflict",
            None,
            None,
            "Root and Score TimeContexts disagree.",
            "Choose one consistent timing context in a compatible editor.",
        ));
    }
    if let Some(context) = current.or(old) {
        score.children.push(context);
    }
    timing::migrate_tempo(root, &mut score)?;
    audio_layers::migrate(&mut score, root)?;
    panning::migrate(root, &mut score, warnings)?;
    root.children.extend([props, score]);
    timing::prepare_states(root, warnings)?;
    root.shape(&["version"], SECTIONS, &[])
}

fn reconcile(context: &mut Element, props: &mut Element, warnings: &mut Vec<Issue>) -> Result<()> {
    if context.many("sampleRate").count() > 1 {
        return Err(context.required("sampleRate")?.issue(
            "cardinality",
            Some("sampleRate"),
            None,
            "Duplicate historical sample rate.",
            "Keep one sample rate.",
        ));
    }
    if let Some(mut rate) = context.take("sampleRate") {
        let value = rate.integer(1, 9_007_199_254_740_991)?;
        if let Some(setting) = props.one("sampleRate") {
            if value != setting.integer(1, 9_007_199_254_740_991)? {
                return Err(rate.issue(
                    "conflict",
                    None,
                    Some(rate.text()?),
                    "Historical sample rate conflicts with ProjectProperties.",
                    "Reconcile both sample rates in a compatible editor.",
                ));
            }
            warnings.push(
                rate.issue(
                    "P-CONTEXT-RATE",
                    None,
                    Some(rate.text()?),
                    "Historical sample rate duplicates the authoritative project value.",
                    "Canonical save safely omits the redundant context rate.",
                )
                .warning(),
            );
        } else {
            rate.content = value.to_string();
            props.children.push(rate);
        }
    }
    if let Some(ppq) = context.take("ppq") {
        if let Some(duplicate) = context.one("ppq") {
            return Err(duplicate.issue(
                "cardinality",
                Some("ppq"),
                None,
                "Duplicate singleton ppq.",
                "Keep one unambiguous value.",
            ));
        }
        if ppq.integer(1, 9_007_199_254_740_991)? != 960 {
            return Err(ppq.issue(
                "value",
                None,
                Some(ppq.text()?),
                "Custom historical PPQ is unsupported.",
                "Convert all project tick positions using a compatible historical editor.",
            ));
        }
        warnings.push(
            ppq.issue(
                "P-PPQ",
                None,
                Some(ppq.text()?),
                "Historical PPQ 960 is redundant with the fixed tick resolution.",
                "Canonical save safely omits this redundant field.",
            )
            .warning(),
        );
    }
    Ok(())
}

/// Before 2.1.10, 0dbfs belonged to the orchestra. Transfer the value to
/// both render profiles and leave all unrelated lines byte-for-byte intact.
fn upgrade_full_scale(root: &mut Element) -> Result<()> {
    let Some(global) = root.children.iter_mut().find(|c| c.name == "globalOrcSco") else {
        return Ok(());
    };
    global.shape(&[], &["globalOrc", "globalSco"], &[])?;
    let Some(orc) = global.children.iter_mut().find(|c| c.name == "globalOrc") else {
        return Ok(());
    };
    let source = orc.text()?;
    if !source.contains("0dbfs") {
        return Ok(());
    }
    // The shared Csound mask preserves byte offsets and newlines across
    // block comments, quotes and extended strings. Never emit the mask.
    let active = super::opcode::active_code_with_spans(source, |_, _| {});
    let mut old = None;
    // Character references can retain a CR even after XML normalization.
    // Keep each surviving line's original separator, including mixed CRLF.
    let mut retained = String::new();
    let mut separator = "";
    let mut start = 0;
    let mut directive = false;
    loop {
        let length = source[start..]
            .find(['\r', '\n'])
            .unwrap_or(source.len() - start);
        let end = start + length;
        let line = &source[start..end];
        let code = &active[start..end];
        let mut keep = Some(line);
        if code.trim_start().starts_with('#') {
            directive = true;
        }

        if line.trim_start().starts_with("0dbfs")
            && let Some(value) = code
                .trim_start()
                .strip_prefix("0dbfs")
                .and_then(|s| s.trim_start().strip_prefix('='))
        {
            let value = value.trim();
            if value.is_empty() || old.is_some_and(|v| v != value) {
                return Err(orc.issue(
                    "conflict",
                    Some("0dbfs"),
                    None,
                    "Empty or conflicting historical 0dbfs assignments.",
                    "Keep a single nonempty 0dbfs setting.",
                ));
            }
            if directive {
                return Err(orc.issue(
                    "conflict", Some("0dbfs"), None,
                    "A preprocessor directive precedes a historical 0dbfs assignment.",
                    "Move the unconditional setting before directives or convert it in a compatible editor.",
                ));
            }
            // Keep the historical whole-line grammar. A masked prefix or
            // embedded span cannot be dropped or folded into a property.
            let end = code.trim_end().len();
            let tail = line[end..].trim_start();
            if line[..end] != code[..end]
                || !(tail.is_empty()
                    || tail.starts_with(';')
                    || tail.starts_with("//")
                    || tail.starts_with("/*"))
            {
                return Err(orc.issue(
                    "conflict",
                    Some("0dbfs"),
                    None,
                    "Cannot isolate a historical 0dbfs assignment from surrounding Csound text.",
                    "Place the assignment on its own line outside comments and strings.",
                ));
            }
            // Never orphan the closing delimiter of a trailing block.
            keep = tail.starts_with("/*").then_some(&line[end..]);
            old = Some(value);
        }
        if let Some(text) = keep {
            retained.push_str(separator);
            retained.push_str(text);
        }
        if end == source.len() {
            break;
        }
        start = end
            + if source[end..].starts_with("\r\n") {
                2
            } else {
                1
            };
        if keep.is_some() {
            separator = &source[end..start];
        }
    }
    let Some(value) = old.map(str::to_owned) else {
        return Ok(());
    };
    orc.content = retained;
    let path = orc.path.clone();
    let mut props = root
        .take("projectProperties")
        .unwrap_or_else(|| Element::container("projectProperties", path.clone()));
    super::properties::Properties::read(&props, &mut vec![])?;
    for (key, enabled) in [
        ("zeroDbFS", false),
        ("diskZeroDbFS", false),
        ("useZeroDbFS", true),
        ("diskUseZeroDbFS", true),
    ] {
        if let Some(n) = props.one(key) {
            if enabled && !n.boolean()? {
                return Err(n.issue(
                    "conflict",
                    Some(key),
                    Some(n.text()?),
                    "Disabled 0dbfs property conflicts with an active historical assignment.",
                    "Resolve the enabled state in a compatible editor.",
                ));
            }
            if !enabled && n.text()?.trim() != value {
                return Err(n.issue(
                    "conflict",
                    Some(key),
                    Some(n.text()?),
                    "Project property conflicts with historical 0dbfs.",
                    "Make the project property and orchestra assignment agree.",
                ));
            }
        } else {
            let mut n = Element::container(key, path.clone());
            n.content = if enabled {
                "true".into()
            } else {
                value.clone()
            };
            props.children.push(n);
        }
    }
    root.children.push(props);
    Ok(())
}

// The 2.3 beta writer placed rows directly inside patternsLayerGroup.
// Validate the destination before moving any rows into it.
fn upgrade_pattern_layers(score: &mut Element) -> Result<()> {
    for group in score
        .children
        .iter_mut()
        .filter(|n| n.name == "patternsLayerGroup")
    {
        if let Some(second) = group.many("patternLayers").nth(1) {
            return Err(second.issue(
                "cardinality",
                Some("patternLayers"),
                None,
                "Duplicate pattern layer container.",
                "Keep one patternLayers container.",
            ));
        }
        if group.one("patternLayer").is_none() {
            continue;
        }
        let mut layers = group
            .take("patternLayers")
            .unwrap_or_else(|| Element::container("patternLayers", group.path.clone()));
        if !layers.children.is_empty() {
            return Err(group.issue(
                "conflict",
                None,
                None,
                "Direct beta pattern layers compete with a populated current container.",
                "Choose one unambiguous pattern layer sequence.",
            ));
        }
        layers.shape(&[], &[], &[])?;
        let (rows, others) = std::mem::take(&mut group.children)
            .into_iter()
            .partition(|n| n.name == "patternLayer");
        layers.children = rows;
        group.children = others;
        group.children.push(layers);
    }
    Ok(())
}
