//! Project-wide XML upgrades. Moved elements retain their original diagnostic paths.
mod audio_layers;
mod panning;
use super::timing;
use super::xml::{Element, Issue, Result};
use std::collections::HashSet;

// A synthesized parameter must never capture a dangling automation reference
// or take an explicit ID from an owner loaded later. Keep source IDs borrowed.
pub(super) struct ParameterIds<'a> {
    prefix: &'a str,
    reserved: HashSet<&'a str>,
    instrument_prefixes: HashSet<&'a str>,
}

impl<'a> ParameterIds<'a> {
    pub(super) fn new(root: &'a Element, prefix: &'a str) -> Self {
        let mut ids = Self {
            prefix,
            reserved: HashSet::new(),
            instrument_prefixes: HashSet::new(),
        };
        ids.reserve(root);
        ids
    }

    fn reserve(&mut self, node: &'a Element) {
        let id = match node.name.as_str() {
            "parameter" => node.attr("uniqueId"),
            "parameterId" => node.text().ok(),
            _ => None,
        };
        if let Some(id) = id
            && id.starts_with(self.prefix)
        {
            self.reserved.insert(id);
            // Both saved parameter lists and controls synthesized from the
            // interface append "-parameter-N" or "-x7-N" to their owner.
            if let Some((stem, _)) = id.rsplit_once('-')
                && let Some(owner) = stem
                    .strip_suffix("-parameter")
                    .or_else(|| stem.strip_suffix("-x7"))
            {
                self.instrument_prefixes.insert(owner);
            }
        }
        for child in &node.children {
            self.reserve(child);
        }
    }

    pub(super) fn mixer_id(&self, index: usize) -> Option<String> {
        if self.prefix.trim().is_empty() || !super::xml::valid_text(self.prefix) {
            return None;
        }
        Some(Self::available(
            format!("{}-{index}", self.prefix),
            &self.reserved,
        ))
    }

    pub(super) fn instrument_prefix(&self, index: usize) -> String {
        Self::available(
            format!("{}-instrument-{index}", self.prefix),
            &self.instrument_prefixes,
        )
    }

    fn available(base: String, reserved: &HashSet<&str>) -> String {
        if !reserved.contains(base.as_str()) {
            return base;
        }
        // Each slot has a distinct base. At most reserved.len() candidates can be taken.
        (0..reserved.len())
            .map(|n| format!("{base}-{n}"))
            .find(|id| !reserved.contains(id.as_str()))
            .unwrap_or_else(|| format!("{base}-{}", reserved.len()))
    }

    pub(super) fn track_prefix(&self) -> String {
        let namespace = format!("{}-track-", self.prefix);
        let occupied = self
            .reserved
            .iter()
            .filter_map(|id| {
                let (ordinal, _) = id.strip_prefix(&namespace)?.split_once('-')?;
                ordinal.parse::<usize>().ok()
            })
            .collect::<HashSet<_>>();
        let ordinal = (0..occupied.len())
            .find(|ordinal| !occupied.contains(ordinal))
            .unwrap_or(occupied.len());
        format!("{namespace}{ordinal}")
    }
}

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

struct Upgrade {
    target: [u32; 3],
    apply: fn(&mut Element) -> Result<()>,
}

const UPGRADES: &[Upgrade] = &[
    Upgrade {
        target: [2, 1, 10],
        apply: upgrade_full_scale,
    },
    Upgrade {
        target: [2, 3, 0],
        apply: upgrade_score,
    },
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
    for step in UPGRADES {
        if parts < step.target || (parts == step.target && preview) {
            (step.apply)(root)?;
        }
    }
    normalize(root, warnings)
}

fn score_conflict(group: &Element, member: Option<&str>) -> Box<Issue> {
    group.issue(
        "conflict",
        member,
        None,
        "Legacy root PolyObject competes with an existing Score.",
        "Combine the score content in a compatible historical editor before loading.",
    )
}

fn upgrade_score(root: &mut Element) -> Result<()> {
    // Older per-object timing fields belong to the new Score, independently of nested state.
    if let Some(mut group) = root.take("soundObject") {
        if root.one("score").is_some() {
            return Err(score_conflict(&group, None));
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

    if let Some(score) = root.children.iter_mut().find(|c| c.name == "score") {
        // A duplicate context takes precedence over malformed beta rows.
        check_score_context(score)?;
        upgrade_pattern_layers(score)?;
    }
    Ok(())
}

fn check_score_context(score: &Element) -> Result<()> {
    if let Some(duplicate) = score.many("timeContext").nth(1) {
        return Err(duplicate.issue(
            "cardinality",
            Some("timeContext"),
            None,
            "Duplicate singleton timeContext.",
            "Keep one unambiguous value.",
        ));
    }
    Ok(())
}

// These rules depend on the surviving XML shape, even for current and future versions.
fn normalize(root: &mut Element, warnings: &mut Vec<Issue>) -> Result<()> {
    if let Some(group) = root.one("soundObject") {
        if root.one("score").is_some() {
            return Err(score_conflict(group, Some("soundObject")));
        }
        return Err(group.issue(
            "member",
            Some("soundObject"),
            None,
            "Root SoundObject was not converted by the versioned project migrations.",
            "Save the PolyObject inside the canonical Score structure in a compatible editor.",
        ));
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
    check_score_context(&score)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_historical_releases_in_strict_order() {
        let targets: Vec<_> = UPGRADES.iter().map(|step| step.target).collect();
        assert_eq!(targets, [[2, 1, 10], [2, 3, 0]]);
        assert!(targets.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(super::super::PROJECT_XML_VERSION, "2.10.1");
        let (current, preview) = version(super::super::PROJECT_XML_VERSION).unwrap();
        assert!(!preview && targets.iter().all(|target| *target <= current));
    }

    #[test]
    fn dispatch_uses_the_original_version_for_both_steps() {
        for (attr, lift, nest) in [
            ("", true, true),
            ("version='2.1'", true, true),
            ("version='2.1.10_beta'", true, true),
            ("version='2.1.10'", false, true),
            ("version='2.3.0_dev'", false, true),
            ("version='2.3'", false, false),
            ("version='2.3.0'", false, false),
            ("version='99'", false, false),
        ] {
            let mut root = Element::parse(&format!(
                "<blueData {attr}><globalOrcSco><globalOrc>0dbfs = 1</globalOrc></globalOrcSco>
                <score><patternsLayerGroup><patternLayer/></patternsLayerGroup></score></blueData>"
            ))
            .unwrap();
            let original = root.attr("version").map(str::to_owned);
            prepare(&mut root, &mut vec![]).unwrap();
            assert_eq!(root.attr("version"), original.as_deref());
            let props = root.required("projectProperties").unwrap();
            let group = root
                .required("score")
                .unwrap()
                .required("patternsLayerGroup")
                .unwrap();
            assert_eq!(props.one("zeroDbFS").is_some(), lift, "{attr}");
            assert_eq!(group.one("patternLayers").is_some(), nest, "{attr}");
        }
    }
}
