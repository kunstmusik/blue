//! Global score assembly and Csound tempo statements. Compare
//! packages/blue-data/src/utilities/csd-render.ts (MIT).
use super::{CompileError, java_double};
use crate::time::{Curve, TempoMap, TempoPoint};

const PATH: &str = "/blueData/score/timeContext/tempoMap";

pub(super) fn global_score(
    project: &str,
    instrument: &str,
    points: &[TempoPoint],
    start: f64,
    end: f64,
    duration: f64,
) -> Result<String, CompileError> {
    let tempo = statement(points, start, end)?;
    let mut score = [project, &tempo, instrument]
        .into_iter()
        .filter(|section| !section.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if score.contains("<RENDER_START_ABSOLUTE>") {
        let absolute = if points.is_empty() {
            if project
                .lines()
                .any(|line| line.trim_start().starts_with('t'))
            {
                return Err(CompileError::new(
                    "/blueData/globalOrcSco/globalSco",
                    "Absolute render start with an authored score tempo is unsupported.",
                ));
            }
            start
        } else {
            TempoMap::new(true, points.to_vec())
                .map_err(|error| CompileError::new(PATH, error))?
                .beats_to_seconds(start)
        };
        if !absolute.is_finite() {
            return Err(CompileError::new(
                PATH,
                "Render start exceeds the tempo map's numeric range.",
            ));
        }
        score = score.replace("<RENDER_START_ABSOLUTE>", &java_double(absolute));
    }
    let offset = java_double(start);
    Ok(score
        .replace("<PROCESSING_START>", &offset)
        .replace("<RENDER_START>", &offset)
        .replace("<TOTAL_DUR>", &java_double(duration)))
}

fn statement(points: &[TempoPoint], start: f64, end: f64) -> Result<String, CompileError> {
    let Some(last) = points.last() else {
        return Ok(String::new());
    };
    if points.len() == 1 || start > last.beat {
        return Ok(format!("t 0 {}", java_double(last.bpm)));
    }

    let mut fields = vec![
        "t 0".to_owned(),
        java_double(boundary(points, start, false)?),
    ];
    for (i, point) in points.iter().enumerate() {
        if point.beat <= start {
            continue;
        }
        if end >= 0.0 && point.beat >= end {
            break;
        }
        let beat = java_double(point.beat - start);
        if i > 0 && points[i - 1].curve == Curve::Constant && points[i - 1].bpm != point.bpm {
            // Two values at the same beat preserve a step instead of a ramp.
            fields.push(beat.clone());
            fields.push(java_double(points[i - 1].bpm));
        }
        fields.push(beat);
        fields.push(java_double(point.bpm));
    }
    if end > 0.0 {
        fields.push(java_double(end - start));
        fields.push(java_double(boundary(points, end, true)?));
    }
    Ok(fields.join(" ") + "\n")
}

fn boundary(points: &[TempoPoint], beat: f64, at_end: bool) -> Result<f64, CompileError> {
    let index = points
        .partition_point(|point| point.beat <= beat)
        .saturating_sub(1);
    let point = points[index];
    if at_end && index > 0 && beat == point.beat && points[index - 1].curve == Curve::Constant {
        return Ok(points[index - 1].bpm);
    }
    let Some(next) = points.get(index + 1) else {
        return Ok(point.bpm);
    };
    if beat <= point.beat || point.curve == Curve::Constant || point.bpm == next.bpm {
        return Ok(point.bpm);
    }
    // Csound ramps interpolate the duration of a beat, not BPM.
    let fraction = (beat - point.beat) / (next.beat - point.beat);
    let initial = 60.0 / point.bpm;
    let bpm = 60.0 / (initial + fraction * (60.0 / next.bpm - initial));
    if !bpm.is_finite() || bpm <= 0.0 {
        return Err(CompileError::new(
            PATH,
            "Tempo ramp exceeds the numeric range.",
        ));
    }
    Ok(bpm)
}
