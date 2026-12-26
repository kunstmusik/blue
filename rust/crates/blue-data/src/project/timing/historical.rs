//! Raw project moves and class-local upgrades shared by all PolyObject inputs.
use super::super::xml::Issue;
use super::{
    Curve, Element, MAX_SAFE_INTEGER, Result, SNAP_VALUES, TempoPoint, TempoSettings, number,
};

pub(in crate::project) fn extract_state(object: &mut Element, root: bool) -> Result<Element> {
    let mut state = Element::container("timeState", object.path.clone());
    for key in [
        "pixelSecond",
        "zoomIterations",
        "snapEnabled",
        "snapValue",
        "timeDisplay",
        "timeUnit",
    ] {
        if root || key != "zoomIterations" {
            if let Some(duplicate) = object.many(key).nth(1) {
                return Err(duplicate.issue(
                    "cardinality",
                    Some(key),
                    None,
                    "Duplicate inline timing field.",
                    "Keep one timing value.",
                ));
            }
            if let Some(field) = object.take(key) {
                state.children.push(field);
            }
        }
    }
    Ok(state)
}

/// Called for both standalone resources and projects, after the Score move.
/// Keep the original field paths and emit diagnostics while the source is available.
pub(in crate::project) fn prepare_states(
    node: &mut Element,
    warnings: &mut Vec<Issue>,
) -> Result<()> {
    if matches!(node.name.as_str(), "soundObject" | "polyObject")
        && (matches!(
            node.attr("type"),
            Some("blue.soundObject.PolyObject" | "PolyObject")
        ) || (node.name == "polyObject" && node.attr("type").is_none()))
    {
        let state = extract_state(node, false)?;
        if let Some(field) = state.children.first() {
            if node.one("timeState").is_some() {
                return Err(field.issue(
                    "conflict",
                    None,
                    None,
                    "PolyObject has both nested and inline TimeState representations.",
                    "Keep either the nested timeState or the historical inline fields.",
                ));
            }
            node.children.push(state);
        }
    }
    if node.name == "soundObject"
        && matches!(
            node.attr("type"),
            Some("PianoRoll" | "blue.soundObject.PianoRoll")
        )
        && let Some(field) = node.one("timeUnit")
    {
        let interval = ruler_interval(field)?;
        warnings.push(
            field.issue(
                "SL-H06",
                None,
                Some(&interval.to_string()),
                "Historical timeUnit controlled PianoRoll ruler ticks and labels; the current editor does not apply that interval.",
                "The interval is retained and saved as timeUnit. Use a compatible editor to edit it until the current editor supports historical intervals.",
            ).warning(),
        );
    }
    if node.name == "timeState" {
        if let Some(field) = node.one("timeUnit") {
            let interval = ruler_interval(field)?;
            warnings.push(
                field.issue(
                    "P-TIME-STATE-HISTORICAL-RULER",
                    Some("timeUnit"),
                    Some(&interval.to_string()),
                    "Historical timeUnit controlled TimeState ruler ticks and labels; the current timeline does not apply that interval.",
                    "The interval is retained and saved as timeUnit. Use a compatible editor to edit it until the current timeline supports historical intervals.",
                ).warning(),
            );
        }
        if let Some(field) = node.one("snapValue")
            && field.number().is_ok_and(|v| v == 0.0)
        {
            warnings.push(
                field
                    .issue(
                        "P-TIME-STATE-ZERO-SNAP",
                        Some("snapValue"),
                        Some(field.text()?.trim()),
                        "Legacy zero snap maps to SIXTY_FOURTH using Java nearest-match behavior.",
                        "The mapped SIXTY_FOURTH value is saved as the canonical snap enum.",
                    )
                    .warning(),
            );
        }
    }
    for child in &mut node.children {
        prepare_states(child, warnings)?;
    }
    Ok(())
}

pub(in crate::project) fn ruler_interval(field: &Element) -> Result<i32> {
    Ok(field.integer(1, i32::MAX.into())? as i32)
}

pub(super) fn zoom(state: &Element) -> Result<i64> {
    let zoom = state
        .one("zoomIterations")
        .map(|f| f.integer(-MAX_SAFE_INTEGER, MAX_SAFE_INTEGER))
        .transpose()?;
    let Some(pixels) = state.one("pixelSecond") else {
        return Ok(zoom.unwrap_or(0));
    };
    let value = pixels.integer(1, MAX_SAFE_INTEGER)?;
    let converted = ((value as f64 / 100.0).log2() * 32.0) as i64;
    if zoom.is_some_and(|z| z != converted) {
        return Err(pixels.issue(
            "conflict",
            None,
            None,
            "Legacy zoom conflicts with zoomIterations.",
            "Keep one consistent zoom value.",
        ));
    }
    Ok(converted)
}

pub(super) fn numeric_snap(field: &Element) -> Result<&'static str> {
    let value = field.number()?;
    if value < 0.0 {
        return Err(field.issue(
            "value",
            None,
            Some(field.text()?.trim()),
            "Legacy snap cannot be negative.",
            "Choose a nonnegative snap interval or a supported enum name.",
        ));
    }
    Ok(nearest_snap(value))
}

pub(in crate::project) fn nearest_snap(value: f64) -> &'static str {
    // Musical intervals precede triplets in Java's tie-breaking order.
    let intervals = [
        4.0,
        2.0,
        1.0,
        0.5,
        0.25,
        0.125,
        0.0625,
        1.0 / 3.0,
        1.0 / 6.0,
        1.0 / 12.0,
    ];
    let mut best = "BEAT";
    let mut distance = f64::MAX;
    for (&name, beats) in SNAP_VALUES.iter().zip(intervals) {
        let diff = (beats - value).abs();
        if diff < distance {
            best = name;
            distance = diff;
        }
    }
    best
}

pub(super) fn read_pair(pair: &Element) -> Result<TempoPoint> {
    pair.shape(&["beat", "tempo"], &["beat", "tempo"], &[])?;
    let value = |key: &str| -> Result<f64> {
        let attr = pair.attr(key).map(|_| pair.attr_number(key)).transpose()?;
        let Some(child) = pair.one(key) else {
            return attr.ok_or_else(|| {
                pair.issue(
                    "cardinality",
                    Some(key),
                    None,
                    "Missing historical tempo coordinate.",
                    "Supply both beat and tempo.",
                )
            });
        };
        let v = child.number()?;
        if attr.is_some_and(|a| a != v) {
            return Err(child.issue(
                "conflict",
                Some(key),
                None,
                "Conflicting tempo coordinate forms.",
                "Make attribute and child values agree.",
            ));
        }
        Ok(v)
    };
    let beat = value("beat")?;
    let bpm = value("tempo")?;
    if beat < 0.0 || bpm <= 0.0 {
        return Err(pair.issue(
            "value",
            None,
            None,
            "Tempo pairs need a nonnegative beat and positive BPM.",
            "Correct the historical tempo point.",
        ));
    }
    Ok(TempoPoint {
        beat,
        bpm,
        curve: Curve::Linear,
    })
}

pub(in crate::project) fn migrate_tempo(root: &mut Element, score: &mut Element) -> Result<()> {
    if let Some(duplicate) = score.many("tempo").nth(1) {
        return Err(duplicate.issue(
            "cardinality",
            Some("tempo"),
            None,
            "Duplicate legacy tempo.",
            "Keep one tempo source.",
        ));
    }
    let mut legacy = match (root.take("tempo"), score.take("tempo")) {
        (None, None) => return Ok(()),
        (Some(root), Some(_)) => {
            return Err(root.issue(
                "conflict",
                None,
                None,
                "Root and Score both declare legacy tempo.",
                "Keep one consistent tempo source.",
            ));
        }
        (Some(t), None) | (None, Some(t)) => t,
    };
    legacy.shape(&[], &["enabled", "visible", "line"], &[])?;
    if let Some(line) = legacy.take("line") {
        convert_line(&line, &mut legacy)?;
    }
    legacy.name = "tempoMap".into();
    let mut context = score
        .take("timeContext")
        .unwrap_or_else(|| Element::container("timeContext", legacy.path.clone()));
    if context.one("tempo").is_some() {
        return Err(legacy.issue(
            "conflict",
            None,
            None,
            "Historical tempo competes with scalar context tempo.",
            "Keep one tempo representation.",
        ));
    }
    if let Some(map) = context.one("tempoMap") {
        let meters = super::read_meters(&context)?;
        if TempoSettings::read(map, &meters)? != TempoSettings::read(&legacy, &meters)? {
            return Err(legacy.issue(
                "conflict",
                None,
                None,
                "Historical tempo conflicts with the current tempo map.",
                "Keep one consistent tempo representation.",
            ));
        }
    } else {
        context.children.push(legacy);
    }
    score.children.push(context);
    Ok(())
}

// Tempo conversion consumes only coordinates. Validate the BigDecimal syntax
// and scale without rounding the coefficient to binary64 or expanding exponents.
fn valid_resolution(raw: &str) -> bool {
    let (mantissa, exponent) = raw.split_once(['e', 'E']).unwrap_or((raw, "0"));
    let Ok(exponent) = exponent.parse::<i64>() else {
        return false;
    };
    let digits = mantissa.strip_prefix(['+', '-']).unwrap_or(mantissa);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    (!whole.is_empty() || !fraction.is_empty())
        && whole
            .bytes()
            .chain(fraction.bytes())
            .all(|d| d.is_ascii_digit())
        && (fraction.len() as i64)
            .checked_sub(exponent)
            .is_some_and(|scale| i32::try_from(scale).is_ok())
}
fn convert_line(line: &Element, map: &mut Element) -> Result<()> {
    line.shape(
        &[
            "min",
            "max",
            "version",
            "name",
            "varName",
            "resolution",
            "bdresolution",
            "color",
            "rightBound",
            "endPointsLinked",
        ],
        &["linePoint", "points"],
        &["linePoint"],
    )?;
    if let (Some(a), Some(b)) = (line.attr("name"), line.attr("varName"))
        && a != b
    {
        return Err(line.issue(
            "conflict",
            Some("@varName"),
            Some(b),
            "Conflicting Line name aliases.",
            "Keep one consistent name.",
        ));
    }
    if line.attr("resolution").is_some() {
        line.attr_number("resolution")?;
    }
    if let Some(raw) = line.attr("bdresolution")
        && !valid_resolution(raw)
    {
        return Err(line.issue(
            "value",
            Some("@bdresolution"),
            Some(raw),
            "Invalid decimal resolution.",
            "Use a decimal with a signed 32-bit scale.",
        ));
    }
    for key in ["rightBound", "endPointsLinked"] {
        if line.attr(key).is_some() {
            line.attr_bool(key)?;
        }
    }
    if line.attr("color").is_some() {
        line.attr_int("color", i32::MIN.into(), i32::MAX.into())?;
    }
    let version = line
        .attr("version")
        .map(|_| line.attr_int("version", 1, 2))
        .transpose()?
        .unwrap_or(1);
    let min = line.attr_number("min")?;
    let max = line.attr_number("max")?;
    if min > max {
        return Err(line.issue(
            "value",
            None,
            None,
            "Line min exceeds max.",
            "Correct the Line bounds.",
        ));
    }
    let mut previous = f64::NEG_INFINITY;
    let mut push = |source: &Element, x: f64, y: f64| -> Result<()> {
        if x < previous {
            return Err(line.issue(
                "conflict",
                None,
                None,
                "Line points are not ordered by x.",
                "Correct the point order.",
            ));
        }
        let bpm = if version == 1 {
            if !(0.0..=1.0).contains(&y) {
                return Err(line.issue(
                    "value",
                    None,
                    Some(&number(y)),
                    "Historical relative Line y is outside 0–1.",
                    "Correct the normalized coordinate.",
                ));
            }
            min + y * (max - min)
        } else {
            y
        };
        if x < 0.0 || x == previous || bpm <= 0.0 || !bpm.is_finite() {
            return Err(line.issue(
                "value",
                None,
                None,
                "Legacy tempo needs distinct nonnegative positions and positive BPM.",
                "Correct the tempo Line before conversion.",
            ));
        }
        previous = x;
        let mut point = Element::container("tempoPoint", source.path.clone());
        point.attributes = vec![
            ("beat".into(), number(x)),
            ("tempo".into(), number(bpm)),
            ("curve".into(), "LINEAR".into()),
        ];
        map.children.push(point);
        Ok(())
    };
    if let Some(old) = line.one("points") {
        if line.one("linePoint").is_some() {
            return Err(old.issue(
                "conflict",
                None,
                None,
                "Legacy and current Line points coexist.",
                "Keep one point representation.",
            ));
        }
        for token in old.text()?.split_whitespace() {
            let (x, y) = token.split_once(',').ok_or_else(|| {
                old.issue(
                    "value",
                    None,
                    Some(token),
                    "Invalid historical Line coordinate pair.",
                    "Use complete x,y pairs.",
                )
            })?;
            push(
                old,
                old.parse_number(x, "#text")?,
                old.parse_number(y, "#text")?,
            )?;
        }
    } else {
        for point in line.many("linePoint") {
            point.shape(&["x", "y"], &[], &[])?;
            push(point, point.attr_number("x")?, point.attr_number("y")?)?;
        }
    }
    Ok(())
}
